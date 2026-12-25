use std::cmp::Ordering;

/// Sort a short list with much less code in the plugin than the standard sorts take. Equal items
/// keep their order. The cost grows with the square of the length: meant for some hundreds of
/// items, or a few thousand at the very most.
pub fn sort_few<T>(items: &mut [T], compare: impl Fn(&T, &T) -> Ordering) {
    for end in 1..items.len() {
        let at = items[..end].partition_point(|one| compare(one, &items[end]) != Ordering::Greater);
        items[at..=end].rotate_right(1);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn equal_items_keep_the_order_they_came_in() {
        for length in 0..40 {
            let mixed: Vec<(u32, usize)> = (0..length).map(|at| ((at as u32 * 7 + 3) % 5, at)).collect();
            let mut ours = mixed.clone();
            super::sort_few(&mut ours, |a, b| a.0.cmp(&b.0));
            let mut theirs = mixed;
            theirs.sort_by_key(|one| one.0);
            assert_eq!(ours, theirs);
        }
    }
}
