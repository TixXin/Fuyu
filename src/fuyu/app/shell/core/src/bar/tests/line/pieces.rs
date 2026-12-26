use crate::bar::line::pieces;

fn length(pieces: &[String]) -> usize {
    pieces.iter().map(|piece| piece.chars().count()).sum()
}

#[test]
fn a_short_line_keeps_its_pieces_and_the_space_between_them() {
    let made = pieces(["正在唱 ", "Hello\n  world", "", " 。 "]);
    assert_eq!(made, ["正在唱", " Hello world", "", " 。"]);
}

#[test]
fn a_line_is_cut_at_64_letters_across_its_pieces() {
    let whole = "字".repeat(40);
    let exact = pieces([whole.as_str(), &whole[..24 * 3]]);
    assert_eq!(length(&exact), 64);
    assert!(!exact[1].ends_with('…'));
    let made = pieces([whole.as_str(), whole.as_str(), "end"]);
    assert_eq!(length(&made), 64);
    assert_eq!(made[1].chars().count(), 24);
    assert!(made[1].ends_with('…') && made[2].is_empty());
}

#[test]
fn only_six_pieces_are_kept_and_the_cut_is_marked() {
    assert_eq!(
        pieces(["1", "2", "3", "4", "5", "6", " "]).concat(),
        "123456"
    );
    let made = pieces(["1", "2", "3", "4", "5", "6", "7", "8"]);
    assert_eq!((made.len(), made.concat().as_str()), (6, "123456…"));
}
