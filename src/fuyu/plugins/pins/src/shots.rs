use std::sync::Arc;
use std::sync::atomic::Ordering;

use fuyu_contracts_capture::actions::{Action, Actions, Place, Ran, Run, ScreenshotActionsV1};
use fuyu_contracts_capture::screenshots::{Screenshots, ScreenshotsV1, Take, Then};
use fuyu_plugin::api::Caller;
use fuyu_plugin::{Cx, Failure};
use fuyu_system_capture::screen::{Point, Rect, Screen, ScreenV1};
use fuyu_system_data::fs::{At, Fs, FsV1};
use fuyu_system_image::Source;
use fuyu_system_image::image::{Image, ImageV1};

use crate::act::removal;
use crate::intake::{self, Added};
use crate::picture::{Change, Style};
use crate::{Act, Pins, full};

pub const PLUGIN: &str = "@fuyu/pins";
pub const PIN: &str = "pin";
pub const BEAUTIFY: &str = "beautify";
const FOLDER: &str = "beautified";
const FILES: u64 = 4;

fn covers(area: Rect, point: Point) -> bool {
    let within = |at: i32, from: i32, length: i32| {
        let past = i64::from(at) - i64::from(from);
        past >= 0 && past < i64::from(length)
    };
    within(point.x, area.x, area.width) && within(point.y, area.y, area.height)
}

async fn scale(screen: &dyn Screen, at: Option<Point>) -> f32 {
    let Some(point) = at else { return 1.0 };
    match screen.displays(Caller::default(), ()).await {
        Ok(told) => told.displays.iter().find(|display| covers(display.bounds, point)).map_or(1.0, |display| display.scale),
        Err(failure) => {
            eprintln!("the displays could not be told: {}", failure.code);
            1.0
        }
    }
}

struct Tools {
    screen: Arc<dyn Screen>,
    fs: Arc<dyn Fs>,
    image: Arc<dyn Image>,
    screenshots: Arc<dyn Screenshots>,
}

async fn beautified(tools: Tools, run: Run, style: Style, data_dir: String) -> Result<(), Failure> {
    let steps = Change::Beautify(style).steps(scale(&*tools.screen, run.picture.at).await);
    tools.fs.create_dir(Caller::default(), At::new(FOLDER.to_owned())).await?;
    let file = format!("{FOLDER}/{}.png", run.run % FILES);
    let made = intake::make(&*tools.image, Source::Path(run.picture.path), steps, file.clone()).await;
    let taken = match made {
        Ok(()) => {
            let take = Take::new().with_path(full(&data_dir, &file)).with_then(Then::Copy);
            tools.screenshots.take(Caller::default(), take).await.map(drop)
        }
        Err(failure) => Err(failure),
    };
    if let Err(failure) = tools.fs.remove(Caller::default(), removal(file)).await {
        eprintln!("a finished picture was not removed: {}", failure.code);
    }
    taken
}

fn report(run: u64, problem: Option<String>, cx: &mut Cx<Act>) {
    let screenshots = cx.service::<ScreenshotActionsV1>();
    let ran = Ran::new(run).with_problem(problem);
    cx.send(async move { screenshots.ran(Caller::default(), ran).await.map(drop) });
}

impl Pins {
    pub(crate) fn offer(&mut self, cx: &mut Cx<Act>) {
        cx.locale().clone_into(&mut self.offered);
        let action = |id: &str, title: &str, icon: &str, order: i32, key: &str| Action::new()
            .with_id(id.to_owned())
            .with_title(cx.tf(title, &[]))
            .with_icon(icon.to_owned())
            .with_order(order)
            .with_places(vec![Place::Toolbar, Place::Card, Place::History])
            .with_key(key.to_owned())
            .with_reads_text(false);
        let actions = vec![action(PIN, "shot.pin", "pin", 10, "t"), action(BEAUTIFY, "shot.beautify", "wand-sparkles", 60, "")];
        let screenshots = cx.service::<ScreenshotActionsV1>();
        cx.run(async move { screenshots.set(Caller::default(), Actions::new(actions)).await }, Act::Offered);
    }

    pub(crate) fn pressed(&mut self, run: Run, cx: &mut Cx<Act>) {
        let id = run.run;
        if run.is_for(PLUGIN, PIN) {
            let n = self.counter.fetch_add(1, Ordering::Relaxed) + 1;
            let (fs, image) = (cx.service::<FsV1>(), cx.service::<ImageV1>());
            let copy = async move { intake::copy_in(&*fs, &*image, Source::Path(run.picture.path), n, run.picture.at).await };
            cx.run(copy, move |added| Act::PinnedShot(id, added));
        } else if run.is_for(PLUGIN, BEAUTIFY) {
            let tools = Tools {
                screen: cx.service::<ScreenV1>(),
                fs: cx.service::<FsV1>(),
                image: cx.service::<ImageV1>(),
                screenshots: cx.service::<ScreenshotsV1>(),
            };
            let work = beautified(tools, run, Style::read(cx), cx.data_dir().to_owned());
            cx.run(work, move |done| Act::Beautified(id, done));
        }
    }

    pub(crate) fn pinned_shot(&mut self, run: u64, added: Result<Added, Failure>, cx: &mut Cx<Act>) {
        let done = added.map(|added| self.add(added, cx));
        Self::ran(run, done, "shot.notPinned", cx);
    }

    pub(crate) fn ran(run: u64, done: Result<(), Failure>, otherwise: &str, cx: &mut Cx<Act>) {
        let problem = done.err().map(|failure| {
            eprintln!("a screenshot was not worked on: {}", failure.code);
            cx.tf(if failure.is(Failure::NOT_FOUND) { "shot.gone" } else { otherwise }, &[])
        });
        report(run, problem, cx);
    }
}
