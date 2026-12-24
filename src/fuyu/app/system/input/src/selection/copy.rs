use std::time::Duration;

use super::{
    port::{Before, ClipboardPort, Clock, Copied, CopiedSelection, Source, Unfinished},
    target::Reach,
};

const SEND_LIMIT: Duration = Duration::from_millis(800);
pub const PUT_BACK_LIMIT: Duration = Duration::from_millis(1_500);
pub const LATE_COPY_LIMIT: Duration = Duration::from_millis(1_750);

pub fn meaningful(text: &str) -> bool {
    !text.trim().is_empty()
}

#[cfg(any(windows, test))]
pub fn wait_for_release(
    mut held: impl FnMut() -> bool,
    mut pause: impl FnMut(Duration),
    limit: Duration,
    poll: Duration,
) -> bool {
    let mut waited = Duration::ZERO;
    while held() {
        if waited >= limit {
            return false;
        }
        pause(poll);
        waited += poll;
    }
    true
}

pub fn only(copied: Option<String>) -> Copied {
    Copied::Done(CopiedSelection {
        copied,
        ..CopiedSelection::default()
    })
}

pub fn refusal(
    taken: Duration,
    is_in_front: bool,
    reach: Reach,
    is_allowed: bool,
) -> Option<Copied> {
    if !is_in_front || reach == Reach::Elevated || !is_allowed {
        return Some(Copied::Dropped);
    }
    (taken > SEND_LIMIT).then_some(Copied::Unsaved)
}

pub fn pause_history_during(port: &mut impl ClipboardPort, wait: impl FnOnce()) {
    port.keep_out_of_history();
    wait();
    port.keep_out_of_history();
}

struct Seen {
    text: Option<String>,
    is_withheld: bool,
    source: Source,
    version: Option<u32>,
    is_settled: bool,
}

fn look(port: &mut impl ClipboardPort) -> Seen {
    let seen = port.version();
    let text = port.text();
    let is_withheld = port.is_private() && !port.may_use_unrecorded();
    let source = port.source();
    if source == Source::Target {
        port.target_left_owner();
    }
    let version = port.version();
    Seen {
        text,
        is_withheld,
        source,
        version,
        is_settled: seen == version,
    }
}

pub fn resume<P: ClipboardPort>(
    port: &mut P,
    unfinished: Unfinished<P::Saved>,
) -> Option<Unfinished<P::Saved>> {
    let Seen {
        source,
        version,
        is_settled,
        ..
    } = look(port);
    let is_same = version == unfinished.before.version;
    let is_known = is_settled && version.is_some() && (is_same || source == Source::Target);
    is_known.then(|| Unfinished {
        before: Before {
            version,
            ..unfinished.before
        },
        has_arrived: unfinished.has_arrived || !is_same,
        ..unfinished
    })
}

pub fn copy_through<P: ClipboardPort>(
    port: &mut P,
    clock: &mut impl Clock,
    resumed: Option<Unfinished<P::Saved>>,
    refused: impl FnOnce(Duration) -> Option<Copied>,
    send_copy: impl FnOnce(),
    wait: Duration,
    poll: Duration,
) -> (Copied, Option<Unfinished<P::Saved>>) {
    let started = clock.now();
    let (mut before, resumed) = match resumed {
        Some(Unfinished {
            before,
            has_arrived,
            is_more_due,
        }) => (before, Some((has_arrived, is_more_due))),
        None => (port.before(), None),
    };
    let is_earlier_due =
        resumed.is_some_and(|(has_arrived, is_more_due)| !has_arrived || is_more_due);
    if before.saved.is_none() {
        eprintln!("the clipboard could not be saved, so the selection was not copied");
        return (Copied::Unsaved, None);
    }
    if let Some(refusal) = refused(clock.now().saturating_sub(started)) {
        eprintln!(
            "the window in front changed or the clipboard took too long to save, so the selection was not copied"
        );
        return (
            refusal,
            resumed.map(|(has_arrived, is_more_due)| Unfinished {
                before,
                has_arrived,
                is_more_due,
            }),
        );
    }
    port.keep_out_of_history();
    send_copy();
    port.keys_sent();
    let mut waited = Duration::ZERO;
    let mut is_let_go = false;
    let mut is_replaced = false;
    let seen = loop {
        let is_touched = before.version.is_none() || port.version() != before.version;
        let mut seen = is_touched.then(|| look(port)).filter(|seen| {
            before.version.is_some()
                || text_changed(before.original.as_deref(), seen.text.as_deref())
        });
        is_let_go |= before.private
            && seen
                .as_ref()
                .is_some_and(|seen| seen.source == Source::Cleared);
        let is_unsigned = seen.as_ref().is_some_and(|seen| is_unsigned(port, seen));
        if let Some(theirs) = seen
            .as_ref()
            .filter(|_| is_unsigned)
            .and_then(|seen| set_aside(port, seen))
        {
            before = theirs;
            (seen, is_replaced, is_let_go) = (None, true, false);
        }
        let is_found = !is_unsigned
            && seen.as_ref().is_some_and(|seen| {
                seen.is_settled && (seen.text.is_some() || seen.source == Source::Other)
            });
        if waited >= wait || is_found {
            break seen;
        }
        clock.pause(poll);
        waited += poll;
        port.user_acted();
    };
    let answer = |copied| {
        Copied::Done(CopiedSelection {
            original: before.original.clone(),
            original_private: before.private,
            copied,
        })
    };
    let Some(seen) = seen else {
        let copied = if is_replaced {
            only(before.original.clone().filter(|_| !before.private))
        } else {
            answer(None)
        };
        let is_counted = before.version.is_some();
        let has_arrived = !is_replaced && resumed.is_some_and(|(has_arrived, _)| has_arrived);
        return (
            copied,
            is_counted.then_some(Unfinished {
                before,
                has_arrived,
                is_more_due: is_earlier_due || has_arrived,
            }),
        );
    };
    if matches!(seen.source, Source::Other | Source::Cleared) {
        let is_expected = seen.source == Source::Cleared && before.version.is_some() && !is_let_go;
        let version = if seen.is_settled {
            seen.version
        } else {
            before.version
        };
        let unfinished = Unfinished {
            before: Before { version, ..before },
            has_arrived: false,
            is_more_due: is_earlier_due,
        };
        return (
            Copied::Done(CopiedSelection::default()),
            is_expected.then_some(unfinished),
        );
    }
    let is_unsigned = is_unsigned(port, &seen);
    let copied = if seen.is_withheld {
        Copied::Done(CopiedSelection::default())
    } else if is_unsigned {
        only(seen.text.filter(|_| seen.is_settled))
    } else {
        answer(seen.text.filter(|_| seen.is_settled))
    };
    if is_unsigned || is_let_go || port.user_acted() == Some(true) {
        return (copied, None);
    }
    let unfinished = Unfinished {
        before: Before {
            version: seen.version,
            ..before
        },
        has_arrived: true,
        is_more_due: is_earlier_due,
    };
    (copied, put_back_once(port, unfinished))
}

fn is_unsigned(port: &mut impl ClipboardPort, seen: &Seen) -> bool {
    seen.version.is_some() && seen.source == Source::Unowned && port.has_target_left_owner()
}

fn set_aside<P: ClipboardPort>(port: &mut P, seen: &Seen) -> Option<Before<P::Saved>> {
    Some(port.before()).filter(|theirs| {
        seen.is_settled && theirs.saved.is_some() && theirs.version == seen.version
    })
}

fn put_back_once<P: ClipboardPort>(
    port: &mut P,
    mut unfinished: Unfinished<P::Saved>,
) -> Option<Unfinished<P::Saved>> {
    let version = unfinished.before.version;
    match port.put_back_over(unfinished.before.saved.as_ref()?, version) {
        Ok(true) if unfinished.is_more_due => {
            unfinished.before.version = port.version();
            unfinished.has_arrived = port.source() == Source::Target;
            Some(unfinished)
        }
        Ok(true) => None,
        Err(error) if version.is_none() => {
            eprintln!("failed to restore the clipboard after copying a selection: {error}");
            None
        }
        Ok(false) | Err(_) => Some(unfinished),
    }
}

pub fn finish<P: ClipboardPort>(
    port: &mut P,
    clock: &mut impl Clock,
    mut unfinished: Unfinished<P::Saved>,
    is_wanted: impl Fn() -> bool,
    poll: Duration,
) -> Option<Unfinished<P::Saved>> {
    let started = clock.now();
    loop {
        if !unfinished.has_arrived {
            unfinished = wait_for_late_copy(port, clock, unfinished, started, &is_wanted, poll)?;
        }
        if unfinished.has_arrived {
            unfinished = keep_putting_back(port, clock, unfinished, &is_wanted, poll)?;
        }
        if is_wanted() {
            return Some(unfinished);
        }
    }
}

fn keep_putting_back<P: ClipboardPort>(
    port: &mut P,
    clock: &mut impl Clock,
    mut unfinished: Unfinished<P::Saved>,
    is_wanted: &impl Fn() -> bool,
    poll: Duration,
) -> Option<Unfinished<P::Saved>> {
    let started = clock.now();
    while !is_wanted() {
        if clock.now().saturating_sub(started) >= PUT_BACK_LIMIT {
            eprintln!(
                "the clipboard stayed in use, so it was not restored after copying a selection"
            );
            return None;
        }
        clock.pause(poll);
        port.keep_out_of_history();
        if port.version() != unfinished.before.version {
            let has_acted = port.user_acted() != Some(false);
            let Seen {
                source,
                version,
                is_settled,
                ..
            } = look(port);
            match source {
                Source::Target if has_acted && is_wanted() => return Some(unfinished),
                Source::Target if !has_acted && is_settled => unfinished.before.version = version,
                Source::Target if !has_acted => continue,
                Source::Cleared if !unfinished.before.private => continue,
                _ => return None,
            }
        }
        unfinished = put_back_once(port, unfinished)?;
        if !unfinished.has_arrived {
            break;
        }
    }
    Some(unfinished)
}

fn wait_for_late_copy<P: ClipboardPort>(
    port: &mut P,
    clock: &mut impl Clock,
    mut unfinished: Unfinished<P::Saved>,
    started: Duration,
    is_wanted: &impl Fn() -> bool,
    poll: Duration,
) -> Option<Unfinished<P::Saved>> {
    let mut cleared = None;
    while clock.now().saturating_sub(started) < LATE_COPY_LIMIT {
        let is_touched = port.version() != unfinished.before.version;
        let has_acted = port.user_acted() != Some(false);
        if is_touched {
            let Seen {
                source,
                version,
                is_settled,
                ..
            } = look(port);
            match source {
                Source::Target if is_settled && (!has_acted || is_wanted()) => {
                    unfinished.before.version = version;
                    unfinished.has_arrived = true;
                    return Some(unfinished);
                }
                Source::Target if !has_acted || is_wanted() => {}
                Source::Cleared if !unfinished.before.private => {
                    if is_wanted() && is_settled && cleared == version {
                        unfinished.before.version = version;
                        return Some(unfinished);
                    }
                    cleared = version;
                }
                _ => return None,
            }
        } else if is_wanted() {
            return Some(unfinished);
        }
        if !has_acted {
            port.keep_late_copy_out_of_history();
        }
        clock.pause(poll);
    }
    None
}

fn text_changed(original: Option<&str>, after: Option<&str>) -> bool {
    after.is_some_and(|after| meaningful(after) && original.map(str::trim) != Some(after.trim()))
}
