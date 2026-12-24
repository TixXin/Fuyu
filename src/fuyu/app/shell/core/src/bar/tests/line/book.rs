use crate::{
    arbiter::lane::Lane,
    bar::line::{Line, Lines, PATIENCE_MS, TURN_MS},
};

const SECOND: f64 = 1_000.0;
const MINUTE: f64 = 60.0 * SECOND;

struct Bench {
    lines: Lines,
    asked: Vec<Line>,
    order: Vec<String>,
    revision: u64,
    visible: bool,
    ended: Vec<String>,
}

fn bench() -> Bench {
    Bench {
        lines: Lines::default(),
        asked: Vec::new(),
        order: Vec::new(),
        revision: 0,
        visible: true,
        ended: Vec::new(),
    }
}

impl Bench {
    fn put(&mut self, key: &str, lane: Lane, lasts_ms: Option<f64>, now: f64) {
        self.revision += 1;
        let line = Line {
            key: key.to_owned(),
            plugin: key.split('/').next().unwrap_or_default().to_owned(),
            lane,
            lasts_ms,
            revision: self.revision,
        };
        match self.asked.iter_mut().find(|known| known.key == key) {
            Some(known) => *known = line,
            None => self.asked.push(line),
        }
        self.send(now);
    }

    fn send(&mut self, now: f64) {
        self.lines.put(self.asked.clone(), now);
    }

    fn take(&mut self, key: &str, now: f64) {
        self.asked.retain(|line| line.key != key);
        self.send(now);
    }

    fn at(&mut self, now: f64) -> Option<String> {
        let ended = self
            .lines
            .turn(self.visible, &self.order, |_, lane| lane, now);
        self.ended.extend(ended.into_iter().map(|over| over.key));
        self.lines.front().map(str::to_owned)
    }

    fn walk(&mut self, from: f64, until: f64) -> Vec<(f64, Option<String>)> {
        let mut seen = vec![(from, self.at(from))];
        let mut now = from;
        while let Some(due) = self.lines.due_at(now).filter(|due| *due <= until) {
            assert!(due > now, "it would wake for nothing at {now}");
            now = due;
            let front = self.at(now);
            if seen.last().is_none_or(|(_, last)| *last != front) {
                seen.push((now, front));
            }
        }
        seen
    }
}

fn some(key: &str) -> Option<String> {
    Some(key.to_owned())
}

#[test]
fn a_line_leaves_by_itself_after_the_time_of_its_lane() {
    for (lane, asked, lasts) in [
        (Lane::Ongoing, None, Some(MINUTE)),
        (Lane::Ongoing, Some(8.0 * SECOND), Some(8.0 * SECOND)),
        (Lane::Ongoing, Some(100.0 * MINUTE), Some(60.0 * MINUTE)),
        (Lane::NeedsYou, None, Some(30.0 * SECOND)),
        (Lane::NeedsYou, Some(100.0 * MINUTE), Some(5.0 * MINUTE)),
        (Lane::Ambient, None, None),
        (Lane::Ambient, Some(100.0 * MINUTE), Some(60.0 * MINUTE)),
    ] {
        let mut bench = bench();
        bench.put("a", lane, asked, 0.0);
        let mut seen = vec![(0.0, some("a"))];
        seen.extend(lasts.map(|lasts| (lasts, None)));
        assert_eq!(bench.walk(0.0, 200.0 * MINUTE), seen, "{lane:?} {asked:?}");
        assert_eq!(bench.ended.len(), usize::from(lasts.is_some()));
    }
}

#[test]
fn a_plugin_has_two_lines_at_most_and_one_shows_at_a_time() {
    let mut bench = bench();
    for key in ["a/1", "a/2", "a/3"] {
        bench.put(key, Lane::Ongoing, None, 0.0);
    }
    let turns = [
        (0.0, some("a/1")),
        (MINUTE, some("a/2")),
        (MINUTE + TURN_MS, None),
    ];
    assert_eq!(bench.walk(0.0, 10.0 * MINUTE), turns);
    bench.take("a/1", 11.0 * MINUTE);
    assert_eq!(bench.at(11.0 * MINUTE), some("a/3"));
}

#[test]
fn the_lane_goes_first_then_the_users_order_then_the_newest() {
    let mut bench = bench();
    bench.put("lyrics", Lane::Ongoing, None, 0.0);
    bench.put("todos", Lane::Ambient, None, 10.0 * SECOND);
    assert_eq!(bench.at(10.0 * SECOND), some("lyrics"));
    bench.put("agent", Lane::Ongoing, None, 20.0 * SECOND);
    assert_eq!(bench.at(20.0 * SECOND), some("agent"));
    bench.order = vec!["lyrics".to_owned()];
    assert_eq!(bench.at(30.0 * SECOND), some("lyrics"));
    bench.put("agent", Lane::NeedsYou, None, 31.0 * SECOND);
    assert_eq!(bench.at(31.0 * SECOND), some("agent"));
}

#[test]
fn a_demoted_plugin_gives_way() {
    let mut bench = bench();
    bench.put("calm", Lane::Ongoing, None, 0.0);
    bench.put("loud", Lane::NeedsYou, None, 0.0);
    let lane_of = |plugin: &str, lane| {
        if plugin == "loud" {
            Lane::Ambient
        } else {
            lane
        }
    };
    bench.lines.turn(true, &[], lane_of, 0.0);
    assert_eq!(bench.lines.front(), Some("calm"));
}

#[test]
fn putting_the_same_line_again_changes_it_and_does_not_make_it_new() {
    let mut bench = bench();
    bench.put("lyrics", Lane::Ongoing, None, 0.0);
    bench.put("agent", Lane::Ongoing, None, 10.0 * SECOND);
    bench.at(10.0 * SECOND);
    bench.put("lyrics", Lane::Ongoing, None, 20.0 * SECOND);
    assert_eq!(bench.at(20.0 * SECOND), some("agent"));
    let seen = bench.walk(20.0 * SECOND, 90.0 * SECOND);
    let left = (70.0 * SECOND, some("lyrics"));
    assert_eq!(
        seen,
        [(20.0 * SECOND, some("agent")), left, (80.0 * SECOND, None)]
    );
}

#[test]
fn asking_for_the_very_same_line_again_does_not_give_it_more_time() {
    let mut bench = bench();
    bench.put("a", Lane::Ongoing, None, 0.0);
    bench.at(0.0);
    bench.send(50.0 * SECOND);
    assert_eq!(bench.at(MINUTE), None);
    bench.send(61.0 * SECOND);
    assert_eq!(bench.at(61.0 * SECOND), None);
    assert_eq!(bench.ended, ["a"]);
    bench.put("a", Lane::Ongoing, None, 62.0 * SECOND);
    assert_eq!(bench.at(62.0 * SECOND), some("a"));
}

#[test]
fn a_line_that_starts_to_need_you_is_new_and_one_that_calms_down_is_not() {
    let mut bench = bench();
    bench.put("agent", Lane::Ambient, None, 0.0);
    bench.put("lyrics", Lane::Ongoing, None, 10.0 * SECOND);
    assert_eq!(bench.at(10.0 * SECOND), some("lyrics"));
    bench.put("agent", Lane::Ongoing, None, 20.0 * SECOND);
    assert_eq!(bench.at(20.0 * SECOND), some("agent"));
    bench.put("lyrics", Lane::NeedsYou, None, 30.0 * SECOND);
    assert_eq!(bench.at(30.0 * SECOND), some("lyrics"));
    bench.put("agent", Lane::NeedsYou, None, 40.0 * SECOND);
    bench.put("lyrics", Lane::Ongoing, None, 41.0 * SECOND);
    bench.put("agent", Lane::Ongoing, None, 41.0 * SECOND);
    assert_eq!(bench.at(41.0 * SECOND), some("agent"));
}

#[test]
fn lines_that_land_together_take_turns_instead_of_hiding_each_other() {
    let mut bench = bench();
    bench.put("agent", Lane::Ongoing, Some(TURN_MS), 0.0);
    bench.put("calendar", Lane::Ongoing, Some(TURN_MS), 0.0);
    bench.put("todos", Lane::Ambient, None, 0.0);
    let turns = [
        (0.0, some("agent")),
        (TURN_MS, some("calendar")),
        (2.0 * TURN_MS, some("todos")),
    ];
    assert_eq!(bench.walk(0.0, MINUTE), turns);
}

#[test]
fn a_line_taken_away_before_its_turn_never_shows() {
    let mut bench = bench();
    bench.put("agent", Lane::Ongoing, Some(TURN_MS), 0.0);
    bench.put("calendar", Lane::Ongoing, Some(TURN_MS), 0.0);
    bench.at(0.0);
    bench.take("calendar", SECOND);
    let turns = [(SECOND, some("agent")), (TURN_MS, None)];
    assert_eq!(bench.walk(SECOND, MINUTE), turns);
}

#[test]
fn a_newer_line_waits_until_the_one_showing_has_had_its_four_seconds() {
    let mut bench = bench();
    bench.put("agent", Lane::Ongoing, None, 0.0);
    bench.at(0.0);
    bench.put("calendar", Lane::Ongoing, Some(TURN_MS), SECOND);
    let turns = [
        (SECOND, some("agent")),
        (TURN_MS, some("calendar")),
        (2.0 * TURN_MS, some("agent")),
        (MINUTE, None),
    ];
    assert_eq!(bench.walk(SECOND, 2.0 * MINUTE), turns);
    bench.put("agent", Lane::Ongoing, None, 0.0);
    bench.at(0.0);
    bench.put("bell", Lane::NeedsYou, None, SECOND);
    assert_eq!(bench.at(SECOND), some("bell"));
}

#[test]
fn time_covered_by_something_else_does_not_count_but_a_line_does_not_wait_for_ever() {
    let mut bench = bench();
    bench.visible = false;
    bench.put("agent", Lane::Ongoing, Some(TURN_MS), 0.0);
    bench.at(0.0);
    bench.at(10.0 * SECOND);
    bench.visible = true;
    let seen = bench.walk(10.0 * SECOND, MINUTE);
    assert_eq!(
        seen,
        [(10.0 * SECOND, some("agent")), (14.0 * SECOND, None)]
    );
    bench.visible = false;
    bench.put("agent", Lane::Ongoing, Some(TURN_MS), 100.0 * SECOND);
    let seen = bench.walk(100.0 * SECOND, 10.0 * MINUTE);
    let gone = 100.0 * SECOND + TURN_MS + PATIENCE_MS;
    assert_eq!(seen, [(100.0 * SECOND, some("agent")), (gone, None)]);
}

#[test]
fn a_waiting_line_leaves_at_once_when_it_is_answered_or_the_island_is_opened() {
    let mut bench = bench();
    bench.put("lyrics", Lane::Ongoing, None, 0.0);
    bench.put("agent", Lane::NeedsYou, None, 0.0);
    assert_eq!(bench.at(SECOND), some("agent"));
    bench.take("agent", 2.0 * SECOND);
    assert_eq!(bench.at(2.0 * SECOND), some("lyrics"));
    bench.put("agent", Lane::NeedsYou, None, 3.0 * SECOND);
    assert_eq!(bench.at(3.0 * SECOND), some("agent"));
    bench.lines.looked(4.0 * SECOND);
    assert_eq!(bench.at(4.0 * SECOND), some("lyrics"));
    assert_eq!(bench.ended, ["agent"]);
    bench.send(5.0 * SECOND);
    assert_eq!(bench.at(5.0 * SECOND), some("lyrics"));
}
