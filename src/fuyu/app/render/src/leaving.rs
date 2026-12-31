use std::{collections::HashSet, time::{Duration, Instant}};

use app_kit::moving::Course;
use fuyu_view::{Node, Pose, Stack};
use gpui::SharedString;

use crate::{convert, draw::names};

const MOST: usize = 16;

#[derive(Clone)]
pub(crate) struct Ghost {
    pub path: SharedString,
    pub name: SharedString,
    pub index: usize,
    pub node: Node,
    pub to: Pose,
    pub course: Course,
    pub since: Instant,
}

impl Ghost {
    fn is_there(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.since) < self.course.lasts()
    }
}

pub(crate) fn inside(path: &SharedString, name: &SharedString) -> SharedString {
    format!("{path}/{name}").into()
}

fn leaves(node: &Node) -> bool {
    let Node::Stack(stack) = node else { return false };
    stack.motion.as_ref().is_some_and(|motion| motion.leave.is_some()) || stack.children.iter().any(leaves)
}

fn compare(path: &SharedString, old: &Stack, new: &Stack, now: Instant, found: &mut Vec<Ghost>) {
    let (before, after) = (names("", &old.children), names("", &new.children));
    let kept: HashSet<_> = after.iter().collect();
    for (index, (name, child)) in before.iter().zip(&old.children).enumerate() {
        let Node::Stack(stack) = child else { continue };
        if kept.contains(name) {
            let twin = after.iter().position(|other| other == name).and_then(|at| new.children.get(at));
            if let Some(Node::Stack(twin)) = twin {
                compare(&inside(path, name), stack, twin, now, found);
            }
            continue;
        }
        let Some((motion, to)) = stack.motion.as_ref().and_then(|motion| Some((motion, motion.leave?))) else { continue };
        if !stack.key.is_empty() && found.len() < MOST {
            let course = Course { wait: Duration::ZERO, ..convert::course(motion) };
            found.push(Ghost { path: path.clone(), name: name.clone(), index, node: child.clone(), to, course, since: now });
        }
    }
}

pub(crate) fn replaced(ghosts: &mut Vec<Ghost>, old: Option<&Node>, new: &Node, now: Instant) {
    let still_there = |path: &SharedString, name: &SharedString| {
        fn look(node: &Node, at: &SharedString, path: &SharedString, name: &SharedString) -> bool {
            let Node::Stack(stack) = node else { return false };
            let all = names("", &stack.children);
            if at == path {
                return all.contains(name);
            }
            all.iter().zip(&stack.children).any(|(own, child)| {
                let next = inside(at, own);
                path.starts_with(next.as_ref()) && look(child, &next, path, name)
            })
        }
        look(new, &"root".into(), path, name)
    };
    ghosts.retain(|ghost| ghost.is_there(now) && !still_there(&ghost.path, &ghost.name));
    if let (Some(old @ Node::Stack(before)), Node::Stack(after)) = (old, new)
        && leaves(old)
    {
        compare(&"root".into(), before, after, now, ghosts);
    }
}

pub(crate) fn forget_gone(ghosts: &mut Vec<Ghost>, now: Instant) {
    ghosts.retain(|ghost| ghost.is_there(now));
}

#[cfg(test)]
mod tests {
    use fuyu_view::{Motion, column, text};

    use super::*;

    fn card(key: &str) -> Node {
        column([text(key)]).key(key).motion(Motion::enter(Pose::hidden()).leave(Pose::hidden()).millis(200)).into()
    }

    #[test]
    fn a_block_taken_away_stays_until_its_motion_ends() {
        let now = Instant::now();
        let mut ghosts = Vec::new();
        replaced(&mut ghosts, Some(&column([card("a"), card("b")]).into()), &column([card("b")]).into(), now);
        assert_eq!(ghosts.iter().map(|ghost| (ghost.name.as_ref(), ghost.index)).collect::<Vec<_>>(), [("stack:a#1", 0)]);
        forget_gone(&mut ghosts, now + Duration::from_millis(199));
        assert_eq!(ghosts.len(), 1);
        forget_gone(&mut ghosts, now + Duration::from_millis(200));
        assert!(ghosts.is_empty());
    }

    #[test]
    fn a_block_that_comes_back_is_not_drawn_twice() {
        let now = Instant::now();
        let (both, one): (Node, Node) = (column([card("a"), card("b")]).into(), column([card("b")]).into());
        let mut ghosts = Vec::new();
        replaced(&mut ghosts, Some(&both), &one, now);
        replaced(&mut ghosts, Some(&one), &both, now);
        assert!(ghosts.is_empty());
    }

    #[test]
    fn a_block_without_a_key_or_a_leaving_pose_is_gone_at_once() {
        let mut ghosts = Vec::new();
        let plain: Node = column([text("a")]).key("a").into();
        let nameless: Node = column([text("b")]).motion(Motion::new().leave(Pose::hidden())).into();
        let empty: Node = column(Vec::<Node>::new()).into();
        replaced(&mut ghosts, Some(&column([plain, nameless]).into()), &empty, Instant::now());
        assert!(ghosts.is_empty());
    }
}
