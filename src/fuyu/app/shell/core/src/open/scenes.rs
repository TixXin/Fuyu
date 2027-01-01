use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use super::{
    apps::{self, AppName, AppRule},
    tuck::TuckedBy,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Scene {
    Fullscreen,
    Maximized,
    Browser,
    Apps,
}

pub const SCENES: [Scene; 4] = [
    Scene::Fullscreen,
    Scene::Maximized,
    Scene::Browser,
    Scene::Apps,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum When {
    Never,
    Scenes,
    Idle,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SceneSettings {
    pub quiet_in_fullscreen: bool,
    pub when_idle: bool,
    pub tucks_in: BTreeSet<Scene>,
    pub kept: BTreeSet<Scene>,
    pub apps: Vec<AppRule>,
    pub never_fullscreen: Vec<AppName>,
}

impl Default for SceneSettings {
    fn default() -> Self {
        Self {
            quiet_in_fullscreen: cfg!(not(target_os = "macos")),
            when_idle: false,
            tucks_in: USUAL.into(),
            kept: BTreeSet::new(),
            apps: Vec::new(),
            never_fullscreen: Vec::new(),
        }
    }
}

const USUAL: [Scene; 2] = [Scene::Fullscreen, Scene::Apps];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Filled {
    pub somewhere: bool,
    pub here: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Front {
    pub process: String,
    pub here: bool,
    pub maximized: bool,
    pub browser: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Busy {
    pub card_shown: bool,
    pub on_taskbar: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Yielding {
    pub quiet: bool,
    pub tuck: bool,
    pub leaves_no_strip: bool,
    pub lets_through: bool,
}

impl AppRule {
    pub fn waits_until_filled(&self) -> bool {
        self.only_when_filled && self.action.tucks()
    }
}

impl SceneSettings {
    pub fn cleaned(self) -> Self {
        Self {
            apps: apps::cleaned(self.apps),
            never_fullscreen: apps::cleaned(self.never_fullscreen),
            ..self
        }
    }

    pub fn watches_fullscreen(&self) -> bool {
        self.quiet_in_fullscreen
            || [Scene::Fullscreen, Scene::Maximized, Scene::Browser]
                .iter()
                .any(|scene| self.tucks_in.contains(scene))
            || self.apps.iter().any(AppRule::waits_until_filled)
    }

    pub fn watches_front(&self) -> bool {
        !self.apps.is_empty()
            || self.tucks_in.contains(&Scene::Maximized)
            || self.tucks_in.contains(&Scene::Browser)
    }

    fn rule(&self, front: Option<&Front>, front_full: bool) -> Option<&AppRule> {
        let front = front?;
        let rule = apps::find(&self.apps, &front.process)?;
        (!rule.waits_until_filled() || front.maximized || front_full).then_some(rule)
    }

    pub fn yielding(&self, filled: Filled, front: Option<&Front>, busy: Busy) -> Yielding {
        let inferred = front.is_some_and(|app| app.here == filled.here);
        self.yielding_on_front(filled, front, inferred, busy)
    }

    pub fn yielding_on_front(
        &self,
        filled: Filled,
        front: Option<&Front>,
        front_full: bool,
        busy: Busy,
    ) -> Yielding {
        let here = front.filter(|front| front.here);
        let rule = self.rule(front, filled.somewhere && front_full);
        let rule_here = rule.filter(|_| here.is_some());
        let filled_here = filled.somewhere && filled.here;
        let quiets = |rule: Option<&AppRule>| rule.is_some_and(|rule| rule.action.quiets());
        let on = |scene| self.tucks_in.contains(&scene);
        let gives_way = (filled_here && on(Scene::Fullscreen))
            || (on(Scene::Apps) && rule_here.is_some_and(|rule| rule.action.tucks()));
        let for_window = !busy.on_taskbar
            && !busy.card_shown
            && !filled.somewhere
            && here.is_some_and(|front| {
                (on(Scene::Maximized) && front.maximized) || (on(Scene::Browser) && front.browser)
            });
        let quiet_here = (filled_here && self.quiet_in_fullscreen) || quiets(rule_here);
        Yielding {
            quiet: (filled.somewhere && self.quiet_in_fullscreen) || quiets(rule),
            tuck: gives_way || for_window,
            leaves_no_strip: gives_way,
            lets_through: quiet_here || gives_way,
        }
    }

    fn has_scenes(&self) -> bool {
        self.tucks_in
            .iter()
            .any(|scene| *scene != Scene::Apps || self.apps.iter().any(|rule| rule.action.tucks()))
    }

    pub fn when(&self) -> When {
        if self.when_idle {
            When::Idle
        } else if self.has_scenes() {
            When::Scenes
        } else {
            When::Never
        }
    }

    pub fn choose(&mut self, when: When) {
        if when == self.when() {
            return;
        }
        self.when_idle = when == When::Idle;
        match when {
            When::Idle => {}
            When::Never => {
                let had_scenes = self.has_scenes();
                let before = std::mem::take(&mut self.tucks_in);
                if had_scenes {
                    self.kept = before;
                }
            }
            When::Scenes if self.has_scenes() => {}
            When::Scenes => {
                self.tucks_in = std::mem::take(&mut self.kept);
                if self.tucks_in.is_empty() {
                    self.tucks_in = USUAL.into();
                }
                if !self.has_scenes() {
                    self.tucks_in.insert(Scene::Fullscreen);
                }
            }
        }
    }

    pub fn set_scene(&mut self, scene: Scene, on: bool) {
        let before = self.has_scenes().then(|| self.tucks_in.clone());
        if on {
            self.tucks_in.insert(scene);
        } else {
            self.tucks_in.remove(&scene);
        }
        if let Some(before) = before.filter(|_| !on && !self.has_scenes()) {
            self.kept = before;
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    Tuck,
    Show,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Yield {
    tuck: bool,
    open: bool,
}

impl Yield {
    pub fn next(
        &mut self,
        tuck: bool,
        open: bool,
        tucked: bool,
        by: Option<TuckedBy>,
    ) -> Option<Move> {
        let before = std::mem::replace(self, Self { tuck, open });
        let by_rule = by == Some(TuckedBy::Rule);
        if !tuck {
            return by_rule.then_some(Move::Show);
        }
        let entered = !before.tuck;
        let just_closed = before.open && !open;
        if tucked || by_rule || !(entered || just_closed) {
            return None;
        }
        self.open = false;
        Some(Move::Tuck)
    }
}
