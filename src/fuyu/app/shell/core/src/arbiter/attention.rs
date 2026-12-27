pub const WINDOW_MS: f64 = 600_000.0;
pub const PER_WINDOW: usize = 3;
pub const DISMISSALS: u32 = 3;
pub const GAP_MS: f64 = 30_000.0;
pub const EXPAND_MAX_MS: f64 = 10_000.0;
pub const FLASH_MAX_MS: f64 = 2_000.0;
pub const USER_EVENT_MS: f64 = 1_000.0;
pub const SUMMON_WINDOW_MS: f64 = 60_000.0;
pub const SUMMONS_PER_WINDOW: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Interrupt {
    Expand,
    Banner,
    Flash,
    OwnPage,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Cause {
    #[default]
    Plugin,
    NeedsAnswer,
    Timer,
    UserEvent {
        at: f64,
    },
    Source(String),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Refused {
    Demoted,
    Quota { retry_ms: f64 },
    TooSoon { retry_ms: f64 },
    SwitchedOff,
    Quiet,
    TooMany,
    NotItsPage,
    CurrentPageHeld,
}

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Demotion {
    pub at: f64,
    pub dismissals: u32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Attention {
    asked: Vec<f64>,
    summoned: Vec<f64>,
    dismissals: u32,
    demotion: Option<Demotion>,
    expanded_at: Option<f64>,
    flashed_at: Option<f64>,
}

impl Cause {
    pub fn must_reach_user(&self) -> bool {
        matches!(self, Self::NeedsAnswer | Self::Timer)
    }

    pub fn checked(self, source_on: impl Fn(&str) -> bool, now: f64) -> Self {
        match self {
            Self::UserEvent { at } if !(0.0..=USER_EVENT_MS).contains(&(now - at)) => Self::Plugin,
            Self::Source(source) if !source_on(&source) => Self::Plugin,
            cause => cause,
        }
    }
}

fn room(times: &mut Vec<f64>, window: f64, most: usize, now: f64) -> Result<(), Refused> {
    times.retain(|at| now - at < window);
    if times.len() >= most {
        return Err(Refused::Quota {
            retry_ms: (times[0] + window - now).max(1.0),
        });
    }
    Ok(())
}

impl Attention {
    pub fn demoted(demotion: Demotion) -> Self {
        Self {
            demotion: Some(demotion),
            dismissals: demotion.dismissals,
            ..Self::default()
        }
    }

    pub fn demotion(&self) -> Option<Demotion> {
        self.demotion
    }

    pub fn ask(&mut self, kind: Interrupt, cause: &Cause, now: f64) -> Result<(), Refused> {
        self.admit(kind, cause, now, true)
    }

    pub(super) fn alongside(&mut self, kind: Interrupt, cause: &Cause, now: f64) -> Result<(), Refused> {
        self.admit(kind, cause, now, false)
    }

    fn admit(&mut self, kind: Interrupt, cause: &Cause, now: f64, charge: bool) -> Result<(), Refused> {
        if self.demotion.is_some() && !cause.must_reach_user() {
            return Err(Refused::Demoted);
        }
        let last = match kind {
            Interrupt::Expand => Some(&mut self.expanded_at),
            Interrupt::Flash => Some(&mut self.flashed_at),
            Interrupt::Banner | Interrupt::OwnPage => None,
        };
        let by_user = matches!(cause, Cause::UserEvent { .. });
        if let Some(at) = last.as_ref().and_then(|last| **last)
            && !by_user
            && now - at < GAP_MS
        {
            return Err(Refused::TooSoon {
                retry_ms: at + GAP_MS - now,
            });
        }
        if charge && *cause == Cause::Plugin {
            room(&mut self.asked, WINDOW_MS, PER_WINDOW, now)?;
            self.asked.push(now);
        }
        if let Some(last) = last {
            *last = Some(now);
        }
        Ok(())
    }

    pub fn summon(&mut self, now: f64) -> Result<(), Refused> {
        room(
            &mut self.summoned,
            SUMMON_WINDOW_MS,
            SUMMONS_PER_WINDOW,
            now,
        )?;
        self.summoned.push(now);
        Ok(())
    }

    pub fn acted(&mut self, now: f64) -> bool {
        self.dismissals = 0;
        self.asked.retain(|at| now - at < WINDOW_MS);
        self.asked.pop().is_some()
    }

    pub fn dismissed(&mut self, cause: &Cause, now: f64) -> bool {
        if self.demotion.is_some() || cause.must_reach_user() {
            return false;
        }
        self.dismissals += 1;
        if self.dismissals < DISMISSALS {
            return false;
        }
        self.demotion = Some(Demotion {
            at: now,
            dismissals: self.dismissals,
        });
        true
    }

    pub fn restore(&mut self) {
        self.asked.clear();
        self.dismissals = 0;
        self.demotion = None;
    }
}
