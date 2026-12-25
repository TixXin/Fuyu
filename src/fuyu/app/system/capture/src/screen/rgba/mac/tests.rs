use super::*;

#[test]
fn only_large_memory_gets_its_own_pages() {
    assert!(matches!(blank(0), Memory::Heap(_)));
    assert!(matches!(blank(WORTH_ITS_OWN_PAGES - 1), Memory::Heap(_)));
    assert!(matches!(blank(WORTH_ITS_OWN_PAGES), Memory::Pages(_)));
    assert!(matches!(held(vec![1; WORTH_ITS_OWN_PAGES]), Memory::Heap(_)));
}

#[test]
fn pages_that_cannot_be_had_are_refused_and_not_pretended() {
    assert!(Pages::blank(0).is_none());
    assert!(Pages::blank(isize::MAX as usize).is_none());
    assert!(Pages::blank(usize::MAX).is_none());
}

#[test]
fn pages_start_aligned_and_end_where_they_should() {
    let mut memory = blank(WORTH_ITS_OWN_PAGES + 1);
    assert!(matches!(memory, Memory::Pages(_)));
    assert_eq!(memory.as_ptr().addr() % 4096, 0);
    let last = memory.len() - 1;
    (memory[0], memory[last]) = (3, 5);
    assert_eq!((memory[0], memory[1], memory[last]), (3, 0, 5));
    assert_eq!(memory.get(last + 1), None);
}
