use std::sync::Arc;

use app_shell_core::tray::{IslandNow, MenuPick};
use app_shell_native::{Icon, Row, Tray, TrayTold};
use app_shell_settings::{TROUBLE, Target};
use futures::{StreamExt, channel::mpsc::{UnboundedReceiver, UnboundedSender}};
use gpui::AsyncApp;

use super::{Event, Running};
use crate::{
    again::Again,
    goodbye::{Ending, Goodbye, ending, say_and_see_it_end},
    pick::Picking,
    settings::Settings,
    words::Lang,
};

const DIAGNOSE: &str = "diagnose";

fn rows(lang: Lang) -> Vec<Row> {
    let row = |id: String, zh: &str, en: &str| Row::Command {
        id,
        label: if lang == Lang::Zh { zh } else { en }.to_owned(),
        enabled: true,
        on: None,
    };
    vec![
        row(DIAGNOSE.into(), "岛没能打开，查看原因", "Island unavailable. Troubleshoot"),
        row(MenuPick::Settings.name(), "设置", "Settings"),
        Row::Line,
        row(MenuPick::Restart.name(), "重启浮屿", "Restart Fuyu"),
        row(MenuPick::Quit.name(), "退出", "Quit"),
    ]
}

fn show(lang: Lang, events: UnboundedSender<Event>) -> std::io::Result<Tray> {
    let picture = image::load_from_memory(include_bytes!("../../icons/tray.png"))
        .map_err(std::io::Error::other)?.into_rgba8();
    let (width, height) = picture.dimensions();
    let icon = Icon { rgba: picture.into_raw(), width, height };
    let tray = Tray::show(icon, "Fuyu", Arc::new(move |told| drop(events.unbounded_send(Event::Tray(told)))))?;
    tray.menu_on_left_click();
    tray.rows(&rows(lang))?;
    Ok(tray)
}

pub(super) struct Rescue {
    pub settings: Settings,
    pub lang: Lang,
    pub events: UnboundedSender<Event>,
    pub inbox: UnboundedReceiver<Event>,
    pub engine: Running,
    pub goodbye: Arc<Goodbye>,
    pub restart: Arc<Again>,
}

impl Rescue {
    pub(super) async fn run(mut self, why: String, cx: &mut AsyncApp) {
        log::error!("the island window could not open: {why}");
        let tray = cx.update(|_| show(self.lang, self.events));
        if let Err(error) = &tray {
            log::error!("no recovery menu: {error}");
        }
        cx.update(|cx| self.settings.show(Target::Page(TROUBLE), cx));
        let picking = Picking::default();
        while let Some(event) = self.inbox.next().await {
            if super::tray::ask_quit(&event, &self.settings, cx) {
                continue;
            }
            if let Some(end) = ending(&event) {
                self.restart.want(match end {
                    Ending::Quit => None,
                    Ending::Restart(how) => Some(how),
                });
                drop(tray);
                let (said, heard) = futures::channel::oneshot::channel::<()>();
                say_and_see_it_end(self.goodbye, move || drop(said), move || self.restart.open_if_wanted());
                _ = heard.await;
                cx.update(|cx| cx.quit());
                return;
            }
            match event {
                Event::Tray(TrayTold::Picked(id)) if id == MenuPick::Settings.name() => {
                    cx.update(|cx| self.settings.show(Target::Overview, cx));
                }
                Event::Tray(TrayTold::Picked(id)) if id == DIAGNOSE => {
                    cx.update(|cx| self.settings.show(Target::Page(TROUBLE), cx));
                }
                Event::Tray(TrayTold::Picked(id)) => {
                    if let Some(MenuPick::Command { plugin, id }) = MenuPick::read(&id)
                        && let Some(engine) = self.engine.get()
                    {
                        engine.press(&plugin, &id);
                    }
                }
                Event::Handed(_) | Event::Trouble | Event::IslandKey(_) => {
                    cx.update(|cx| self.settings.show(Target::Page(TROUBLE), cx));
                }
                Event::Plugins => {
                    if let (Ok(tray), Some(engine)) = (&tray, self.engine.get()) {
                        let mut menu = rows(self.lang);
                        let commands = crate::tray::rows(engine.kernel().commands(), IslandNow::Off, self.lang);
                        menu.extend(commands.into_iter().filter(|row| matches!(row,
                            Row::Command { id, .. } if matches!(MenuPick::read(id), Some(MenuPick::Command { .. }))
                        )));
                        if let Err(error) = tray.rows(&menu) {
                            log::warn!("recovery menu: {error}");
                        }
                    }
                    cx.update(|cx| self.settings.reload(cx));
                }
                Event::Market => cx.update(|cx| self.settings.reload(cx)),
                Event::Work(work) => work(),
                Event::Leave { answer, .. } => drop(answer.send(true)),
                Event::Settings(plugin) => cx.update(|cx| self.settings.show(Target::Plugin(plugin), cx)),
                Event::Pick(order) => picking.hear(order, cx),
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recovery_has_its_own_way_out_without_the_island_or_plugins() {
        for lang in [Lang::Zh, Lang::En] {
            let entries = rows(lang);
            let ids = entries.iter().filter_map(|row| match row {
                Row::Command { id, enabled: true, .. } => Some(id.as_str()),
                _ => None,
            }).collect::<Vec<_>>();
            assert_eq!(ids, [DIAGNOSE, "settings", "restart", "quit"]);
            for (index, want) in [(2, Ending::Restart(app_shell_settings::Reopen::Usual)), (3, Ending::Quit)] {
                let event = Event::Tray(TrayTold::Picked(ids[index].into()));
                assert_eq!(ending(&event), Some(want));
            }
        }
    }
}
