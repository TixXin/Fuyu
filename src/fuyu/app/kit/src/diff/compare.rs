use std::{collections::HashMap, ops::Range};

use gpui::SharedString;

use crate::code::seen;

use super::DiffRow;

const AROUND: usize = 3;
const MOST_STEPS: usize = 600;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    Same(usize, usize),
    Gone(usize),
    New(usize),
}

fn walk(old: &[u32], new: &[u32]) -> Option<Vec<Step>> {
    let (rows, columns) = (old.len() as i32, new.len() as i32);
    let most = MOST_STEPS.min(old.len() + new.len());
    let middle = most as i32 + 1;
    let mut far = vec![0i32; 2 * most + 3];
    let mut trail: Vec<Vec<i32>> = Vec::new();
    let at = |middle: i32, line: i32| (middle + line) as usize;
    let down = |far: &[i32], middle: i32, line: i32, steps: i32| line == -steps || (line != steps && far[at(middle, line - 1)] < far[at(middle, line + 1)]);
    let mut end = None;
    'search: for steps in 0..=most as i32 {
        trail.push(far[at(middle, -steps)..=at(middle, steps)].to_vec());
        for line in (-steps..=steps).step_by(2) {
            let mut row = if down(&far, middle, line, steps) { far[at(middle, line + 1)] } else { far[at(middle, line - 1)] + 1 };
            while row < rows && row - line < columns && row - line >= 0 && old[row as usize] == new[(row - line) as usize] {
                row += 1;
            }
            far[at(middle, line)] = row;
            if row >= rows && row - line >= columns {
                end = Some(steps);
                break 'search;
            }
        }
    }
    let mut made = Vec::new();
    let (mut row, mut column) = (rows, columns);
    for steps in (0..=end?).rev() {
        let far = &trail[steps as usize];
        let line = row - column;
        let before = if down(far, steps, line, steps) { line + 1 } else { line - 1 };
        let (from_row, from_column) = if steps == 0 { (0, 0) } else { (far[at(steps, before)], far[at(steps, before)] - before) };
        while row > from_row && column > from_column {
            row -= 1;
            column -= 1;
            made.push(Step::Same(row as usize, column as usize));
        }
        if steps > 0 {
            made.push(if before > line { Step::New(from_column as usize) } else { Step::Gone(from_row as usize) });
            (row, column) = (from_row, from_column);
        }
    }
    made.reverse();
    Some(made)
}

fn steps(old: &[&str], new: &[&str]) -> Vec<Step> {
    let mut known: HashMap<&str, u32> = HashMap::new();
    let mut number = |line| {
        let next = known.len() as u32;
        *known.entry(line).or_insert(next)
    };
    let (left, right): (Vec<u32>, Vec<u32>) = (old.iter().map(|line| number(*line)).collect(), new.iter().map(|line| number(*line)).collect());
    let head = left.iter().zip(&right).take_while(|(left, right)| left == right).count();
    let tail = left[head..].iter().rev().zip(right[head..].iter().rev()).take_while(|(left, right)| left == right).count();
    let (rows, columns) = (head..left.len() - tail, head..right.len() - tail);
    let middle = match walk(&left[rows.clone()], &right[columns.clone()]) {
        Some(made) => made
            .into_iter()
            .map(|step| match step {
                Step::Same(row, column) => Step::Same(row + head, column + head),
                Step::Gone(row) => Step::Gone(row + head),
                Step::New(column) => Step::New(column + head),
            })
            .collect(),
        None => rows.map(Step::Gone).chain(columns.map(Step::New)).collect::<Vec<_>>(),
    };
    let mut made: Vec<Step> = (0..head).map(|at| Step::Same(at, at)).collect();
    let mut news = Vec::new();
    for step in middle {
        match step {
            Step::New(_) => news.push(step),
            Step::Gone(_) => made.push(step),
            Step::Same(..) => {
                made.append(&mut news);
                made.push(step);
            }
        }
    }
    made.append(&mut news);
    made.extend((0..tail).rev().map(|back| Step::Same(left.len() - 1 - back, right.len() - 1 - back)));
    made
}

pub(super) fn rows(before: &str, after: &str) -> Vec<DiffRow> {
    let (old, new): (Vec<_>, Vec<_>) = (before.lines().collect(), after.lines().collect());
    let steps = steps(&old, &new);
    let mut near = vec![false; steps.len()];
    for (at, _) in steps.iter().enumerate().filter(|(_, step)| !matches!(step, Step::Same(..))) {
        let end = (at + AROUND + 1).min(steps.len());
        near[at.saturating_sub(AROUND)..end].fill(true);
    }
    if !near.contains(&true) {
        return Vec::new();
    }
    let mut made = Vec::new();
    let mut at = 0;
    while at < steps.len() {
        let hidden = near[at..].iter().take_while(|near| !**near).count();
        if hidden > 1 {
            made.push(DiffRow::Skipped(hidden));
            at += hidden;
            continue;
        }
        made.push(match steps[at] {
            Step::Same(row, column) => DiffRow::Same { old: row + 1, new: column + 1, text: seen(new[column]) },
            Step::Gone(row) => DiffRow::Removed { old: row + 1, text: seen(old[row]) },
            Step::New(column) => DiffRow::Added { new: column + 1, text: seen(new[column]) },
        });
        at += 1;
    }
    made
}

pub(super) fn endings_differ(before: &str, after: &str) -> bool {
    if before.is_empty() || after.is_empty() {
        return false;
    }
    before.contains("\r\n") != after.contains("\r\n") || before.ends_with('\n') != after.ends_with('\n')
}

fn part(old: &str, new: &str) -> Option<(Range<usize>, Range<usize>)> {
    let head: usize = old.chars().zip(new.chars()).take_while(|(old, new)| old == new).map(|(letter, _)| letter.len_utf8()).sum();
    let tail: usize = old[head..].chars().rev().zip(new[head..].chars().rev()).take_while(|(old, new)| old == new).map(|(letter, _)| letter.len_utf8()).sum();
    let shared = old[..head].trim_start().len() + old[old.len() - tail..].trim_end().len();
    (shared * 3 >= old.trim().len().min(new.trim().len()) && shared > 0).then(|| (head..old.len() - tail, head..new.len() - tail))
}

pub(super) fn changed_parts(rows: &[DiffRow]) -> Vec<Range<usize>> {
    let mut parts = vec![0..0; rows.len()];
    let text = |row: &DiffRow| match row {
        DiffRow::Same { text, .. } | DiffRow::Added { text, .. } | DiffRow::Removed { text, .. } => text.clone(),
        DiffRow::Skipped(_) => SharedString::default(),
    };
    let mut at = 0;
    while at < rows.len() {
        let gone = rows[at..].iter().take_while(|row| matches!(row, DiffRow::Removed { .. })).count();
        let new = rows[at + gone..].iter().take_while(|row| matches!(row, DiffRow::Added { .. })).count();
        if gone == new {
            for pair in at..at + gone {
                if let Some((old, fresh)) = part(&text(&rows[pair]), &text(&rows[pair + gone])) {
                    parts[pair] = old;
                    parts[pair + gone] = fresh;
                }
            }
        }
        at += (gone + new).max(1);
    }
    parts
}
