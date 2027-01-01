use app_shell_native::{Pixels, Screen, keeps_out_of_pictures, screens};
use fuyu_api::Frame;
use fuyu_system_capture::screen::{Display, ScreenV1};
use futures::future::{Either, select};
use gpui::Context;

use super::{
    AnyElement, AnyWindowHandle, App, AppContext, Arc, At, Bridge, Cell, Entity, Failure,
    Inside, Kernel, Native, PointEntry, Rc, Rect, RefCell, State, StreamExt, Strip, StripHost,
    StripSpec, Task, UpdateWindow, Value, Window, WindowInfo, missing, mpsc,
};
use super::super::refresh::Request;

fn invalid() -> Failure {
    Failure::new(Failure::BAD_PARAMS, "taskbar screen must be primary or a Windows screen/v1 display id")
}

fn display_id(value: &Value) -> Result<Option<String>, Failure> {
    let id = value.as_str().ok_or_else(invalid)?;
    if id == "primary" {
        return Ok(None);
    }
    let id = id.to_ascii_uppercase();
    let number = id.strip_prefix(r"\\.\DISPLAY").ok_or_else(invalid)?;
    if number.starts_with('0') || !number.bytes().all(|b| b.is_ascii_digit()) || number.parse::<u32>().is_err() {
        return Err(invalid());
    }
    Ok(Some(id))
}

#[derive(Clone)]
struct Choice {
    screen: Option<String>,
    setting: Option<String>,
}

impl Choice {
    fn read(point: &PointEntry) -> Result<Self, Failure> {
        let screen = point.extra.get("screen").map(display_id).transpose()?.flatten();
        let setting = point.extra.get("screen_setting").map(|value| {
            value.as_str()
                .filter(|key| !key.is_empty() && key.trim() == *key && !key.chars().any(char::is_control))
                .map(str::to_owned)
                .ok_or_else(|| Failure::new(Failure::BAD_PARAMS, "invalid taskbar screen_setting"))
        }).transpose()?;
        Ok(Self { screen, setting })
    }

    fn resolve(self, kernel: &Kernel, plugin: &str) -> Result<Option<String>, Failure> {
        let Some(key) = &self.setting else { return Ok(self.screen) };
        let settings = kernel.settings(plugin).map_err(|_| {
            Failure::new(Failure::NOT_READY, "could not read the taskbar screen setting")
        })?;
        self.selected(settings.get(key))
    }

    fn selected(&self, value: Option<&Value>) -> Result<Option<String>, Failure> {
        value.map_or_else(|| Ok(self.screen.clone()), display_id)
    }
}

#[derive(Default)]
struct Monitor {
    requested: String,
    device: Option<String>,
}

impl Monitor {
    fn locate(&mut self, id: &str, displays: &[Display], native: &[Screen]) -> Option<Rect> {
        if self.requested != id {
            self.requested = id.to_owned();
            self.device = None;
        }
        if let Some(device) = &self.device {
            let area = native.iter().find(|screen| screen.id.eq_ignore_ascii_case(device))?.area;
            return Some(Rect::new(area.left, area.top, area.width(), area.height()));
        }
        let bounds = displays.iter().find(|d| d.id.eq_ignore_ascii_case(id))?.bounds;
        let area = Pixels::new(bounds.x, bounds.y, bounds.width, bounds.height);
        self.device = native.iter()
            .find(|screen| screen.area == area && !screen.id.eq_ignore_ascii_case(id))
            .map(|screen| screen.id.clone());
        Some(Rect::new(bounds.x, bounds.y, bounds.width, bounds.height))
    }
}

struct Host {
    inside: Rc<Inside>,
    kernel: Arc<Kernel>,
    choice: Choice,
    monitor: Rc<RefCell<Monitor>>,
    frame: Cell<Option<Frame>>,
}

pub(super) fn create(point: &PointEntry, inside: Rc<Inside>, cx: &mut App) -> Result<Entity<Strip>, Failure> {
    let (spec, private) = {
        let info = inside.info.borrow();
        (StripSpec { name: info.title.clone().into(), width: f64::from(info.bounds.width), screen: None }, info.hide_from_capture)
    };
    if private && !keeps_out_of_pictures() {
        return Err(super::unsupported());
    }
    let host = Rc::new(Host {
        kernel: inside.bridge.upgrade().and_then(|bridge| bridge.kernel()).ok_or_else(missing)?,
        inside,
        choice: Choice::read(point)?,
        monitor: Rc::default(),
        frame: Cell::default(),
    });
    Ok(cx.new(|cx| {
        let mut strip = Strip::new(spec, host, cx);
        strip.hide_from_capture(private);
        strip
    }))
}

pub(super) fn update(strip: &mut Strip, next: &WindowInfo, request: &UpdateWindow, cx: &mut Context<Strip>) {
    if request.title.is_none() && request.bounds.is_none() {
        if request.visible.is_none() && request.hide_from_capture.is_none() {
            strip.refresh_screen(cx);
        }
        return;
    }
    let mut spec = strip.spec().clone();
    spec.name = next.title.clone().into();
    if let Some(bounds) = request.bounds {
        spec.width = f64::from(bounds.width);
    }
    strip.set_spec(spec, cx);
}

impl Bridge {
    pub(in super::super) fn taskbar_dark(&self, at: &At, cx: &App) -> Option<bool> {
        match &self.popups.borrow().get(at)?.native {
            Native::Strip(strip) => Some(strip.read(cx).dark()),
            Native::Popup(_) | Native::Page(_) => None,
        }
    }
}

impl StripHost for Host {
    fn content(&self, window: &mut Window, cx: &mut App) -> AnyElement {
        StripHost::content(&*self.inside, window, cx)
    }

    fn follow_screen(&self, cx: &mut Context<Strip>) -> Option<Task<()>> {
        if self.choice.screen.is_none() && self.choice.setting.is_none() {
            return None;
        }
        let kernel = Arc::clone(&self.kernel);
        let choice = self.choice.clone();
        let inside = Rc::clone(&self.inside);
        let monitor = Rc::clone(&self.monitor);
        Some(cx.spawn(async move |strip, cx| {
            let reader = Arc::clone(&kernel);
            let plugin = Arc::clone(&inside.at.plugin);
            let choice = cx.background_spawn(async move { choice.resolve(&reader, &plugin) }).await;
            let id = match choice {
                Ok(Some(id)) => id,
                Ok(None) => {
                    monitor.take();
                    drop(strip.update(cx, |strip, cx| strip.select_screen(None, cx)));
                    return;
                }
                Err(error) => return cx.update(|cx| inside.fail(error, cx)),
            };
            let (send, mut events) = mpsc::unbounded();
            let _watch = match kernel.listen(ScreenV1::displays(), &(), move |list| {
                _ = send.unbounded_send(list.displays);
            }) {
                Ok(watch) => watch,
                Err(error) => return cx.update(|cx| inside.fail(error, cx)),
            };
            let timeout = cx.background_executor().timer(std::time::Duration::from_secs(3));
            let mut displays = match select(events.next(), timeout).await {
                Either::Left((Some(displays), _)) => displays,
                _ => return cx.update(|cx| inside.fail(Failure::new(Failure::NOT_READY, "no display list from screen/v1"), cx)),
            };
            loop {
                let native = cx.background_spawn(async { screens() }).await;
                let screen = monitor.borrow_mut().locate(&id, &displays, &native);
                if strip.update(cx, |strip, cx| strip.select_screen(screen, cx)).is_err() {
                    return;
                }
                let Some(next) = events.next().await else { return };
                displays = next;
            }
        }))
    }

    fn placed(&self, state: State, shown: Option<(AnyWindowHandle, Rect)>, cx: &mut App) {
        let host = &self.inside;
        let Some((window, rect)) = shown.filter(|_| !host.hidden.get()) else {
            self.frame.set(None);
            if matches!(state, State::BarHidden | State::Covered) {
                host.ready.set(true);
            }
            return StripHost::placed(&**host, state, None, cx);
        };
        let Some(bridge) = host.bridge() else { return };
        let at = &host.at;
        let Some(dark) = bridge.taskbar_dark(at, cx) else { return };
        let frame = Frame::new(rect.width as u32, rect.height as u32, dark);
        let changed = host.window.get() != Some(window);
        if changed && host.window.get().is_some() {
            host.seen(&bridge, None, cx);
        }
        host.frame(&bridge, rect, false, cx);
        host.seen(&bridge, Some(window), cx);
        if self.frame.replace(Some(frame)) != Some(frame) || changed {
            bridge.rooms.borrow_mut().insert(at.clone(), (frame.width, frame.height));
            let request = Request { frame, escaped: bridge.escaped(at), widget: None, retry: false };
            bridge.request(at.clone(), request, cx);
        }
        drop(window.update(cx, |_, window, _| window.refresh()));
    }

    fn failed(&self, cx: &mut App) {
        StripHost::failed(&*self.inside, cx);
    }
}

#[cfg(test)]
mod tests {
    use fuyu_system_capture::screen::Rect as Bounds;
    use serde_json::json;

    use super::*;

    const OTHER: &str = r"\\.\DISPLAY2";

    #[test]
    fn a_setting_can_override_the_manifest_and_choose_primary_again() {
        let mut point: PointEntry = serde_json::from_value(json!({
            "kind": "plugin-window/v1", "id": "strip", "window": "taskbar",
            "title": { "zh": "小条", "en": "Strip" }
        })).unwrap();
        assert_eq!(Choice::read(&point).unwrap().screen, None);
        point.extra.insert("screen".into(), json!(OTHER));
        point.extra.insert("screen_setting".into(), json!("display"));
        let choice = Choice::read(&point).unwrap();
        assert_eq!(choice.setting.as_deref(), Some("display"));
        assert_eq!(choice.selected(None).unwrap().as_deref(), Some(OTHER));
        assert_eq!(choice.selected(Some(&json!("primary"))).unwrap(), None);
        for bad in [json!(null), json!(42), json!(""), json!("left"), json!(r"\\.\DISPLAY0")] {
            assert!(choice.selected(Some(&bad)).unwrap_err().is(Failure::BAD_PARAMS));
            point.extra.insert("screen".into(), bad);
            assert!(Choice::read(&point).is_err());
        }
        point.extra.remove("screen");
        point.extra.insert("screen_setting".into(), json!(false));
        assert!(Choice::read(&point).is_err());
    }

    #[test]
    fn a_display_can_move_and_return_with_a_new_windows_number() {
        let display = |id: &str, x| {
            let bounds = Bounds::new(x, -80, 1920, 1080);
            Display::new(id.into(), bounds, bounds, 1.5, false)
        };
        let native = |id: &str, x| {
            let area = Pixels::new(x, -80, 1920, 1080);
            Screen { id: id.into(), area, work: area, scale: 1.5, primary: false, notch: None }
        };
        let mut monitor = Monitor::default();
        let first = display(OTHER, -1920);
        assert_eq!(
            monitor.locate(OTHER, &[first], &[native("device-a", -1920)]),
            Some(Rect::new(-1920, -80, 1920, 1080))
        );
        assert_eq!(monitor.locate(OTHER, &[], &[]), None);
        let reused = display(OTHER, 1920);
        assert_eq!(monitor.locate(OTHER, &[reused], &[native("device-b", 1920)]), None);
        let next = display(r"\\.\DISPLAY4", 3840);
        assert_eq!(
            monitor.locate(OTHER, &[next], &[native("device-a", 3840)]),
            Some(Rect::new(3840, -80, 1920, 1080))
        );
    }
}
