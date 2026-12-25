#[derive(Clone, Copy, PartialEq, Eq)]
enum ClusterClass {
    Cr,
    Lf,
    Control,
    Extend,
    Zwj,
    RegionalIndicator,
    Prepend,
    SpacingMark,
    L,
    V,
    T,
    Lv,
    Lvt,
    Other,
}

pub fn char_count(text: &str) -> usize {
    text.chars().count()
}

pub fn cut_whole(text: &str, max_chars: usize) -> &str {
    if max_chars == 0 || text.is_empty() {
        return "";
    }
    let mut last_good = 0;
    let mut prev = ClusterClass::Other;
    let mut ri_run = 0usize;
    for (seen, (at, ch)) in text.char_indices().enumerate() {
        let curr = class_of(ch);
        if seen > 0 && can_break(prev, curr, ri_run) {
            last_good = at;
        }
        if seen == max_chars {
            return &text[..last_good];
        }
        if curr == ClusterClass::RegionalIndicator {
            ri_run += 1;
        } else {
            ri_run = 0;
        }
        prev = curr;
    }
    text
}

fn can_break(prev: ClusterClass, curr: ClusterClass, ri_run: usize) -> bool {
    if prev == ClusterClass::Cr && curr == ClusterClass::Lf {
        return false;
    }
    if matches!(prev, ClusterClass::Control | ClusterClass::Cr | ClusterClass::Lf) {
        return true;
    }
    if matches!(curr, ClusterClass::Control | ClusterClass::Cr | ClusterClass::Lf) {
        return true;
    }
    if prev == ClusterClass::L
        && matches!(
            curr,
            ClusterClass::L | ClusterClass::V | ClusterClass::Lv | ClusterClass::Lvt
        )
    {
        return false;
    }
    if matches!(prev, ClusterClass::Lv | ClusterClass::V)
        && matches!(curr, ClusterClass::V | ClusterClass::T)
    {
        return false;
    }
    if matches!(prev, ClusterClass::Lvt | ClusterClass::T) && curr == ClusterClass::T {
        return false;
    }
    if matches!(curr, ClusterClass::Extend | ClusterClass::Zwj | ClusterClass::SpacingMark) {
        return false;
    }
    if prev == ClusterClass::Prepend {
        return false;
    }
    if prev == ClusterClass::Zwj {
        return false;
    }
    if curr == ClusterClass::RegionalIndicator && !ri_run.is_multiple_of(2) {
        return false;
    }
    true
}

fn class_of(ch: char) -> ClusterClass {
    let code = u32::from(ch);
    match code {
        0x000D => ClusterClass::Cr,
        0x000A => ClusterClass::Lf,
        0x200D => ClusterClass::Zwj,
        0x1F1E6..=0x1F1FF => ClusterClass::RegionalIndicator,
        0x0000..=0x001F | 0x007F..=0x009F | 0x2028..=0x2029 => ClusterClass::Control,
        0x0600..=0x0605 | 0x06DD | 0x070F | 0x0890..=0x0891 | 0x08E2 => ClusterClass::Prepend,
        0x1100..=0x115F | 0xA960..=0xA97C => ClusterClass::L,
        0x1160..=0x11A7 | 0xD7B0..=0xD7C6 => ClusterClass::V,
        0x11A8..=0x11FF | 0xD7CB..=0xD7FB => ClusterClass::T,
        0xAC00..=0xD7A3 => {
            if (code - 0xAC00).is_multiple_of(28) {
                ClusterClass::Lv
            } else {
                ClusterClass::Lvt
            }
        }
        _ if is_extend(code) => ClusterClass::Extend,
        _ if is_spacing_mark(code) => ClusterClass::SpacingMark,
        _ => ClusterClass::Other,
    }
}

fn is_extend(code: u32) -> bool {
    matches!(
        code,
        0x0300..=0x036F
            | 0x0483..=0x0489
            | 0x0591..=0x05BD
            | 0x05BF
            | 0x05C1..=0x05C2
            | 0x05C4..=0x05C5
            | 0x05C7
            | 0x0610..=0x061A
            | 0x064B..=0x065F
            | 0x0670
            | 0x06D6..=0x06DC
            | 0x06DF..=0x06E4
            | 0x06E7..=0x06E8
            | 0x06EA..=0x06ED
            | 0x0711
            | 0x0730..=0x074A
            | 0x07A6..=0x07B0
            | 0x07EB..=0x07F3
            | 0x07FD
            | 0x0816..=0x0819
            | 0x081B..=0x0823
            | 0x0825..=0x0827
            | 0x0829..=0x082D
            | 0x0859..=0x085B
            | 0x0898..=0x089F
            | 0x08CA..=0x0902
            | 0x093A
            | 0x093C
            | 0x0941..=0x0948
            | 0x094D
            | 0x0951..=0x0957
            | 0x0962..=0x0963
            | 0x0E31
            | 0x0E34..=0x0E3A
            | 0x0E47..=0x0E4E
            | 0x1AB0..=0x1AFF
            | 0x1DC0..=0x1DFF
            | 0x200C
            | 0x20D0..=0x20FF
            | 0x302A..=0x302F
            | 0x3099..=0x309A
            | 0xFE00..=0xFE0F
            | 0xFE20..=0xFE2F
            | 0x1F3FB..=0x1F3FF
            | 0xE0020..=0xE007F
            | 0xE0100..=0xE01EF
    )
}

fn is_spacing_mark(code: u32) -> bool {
    matches!(
        code,
        0x0903
            | 0x093B
            | 0x093E..=0x0940
            | 0x0949..=0x094C
            | 0x094E..=0x094F
            | 0x0981..=0x0983
            | 0x09BE..=0x09C0
            | 0x09C7..=0x09C8
            | 0x09CB..=0x09CC
            | 0x09D7
            | 0x0A01..=0x0A03
            | 0x0A3E..=0x0A40
            | 0x0A81..=0x0A83
            | 0x0ABE..=0x0AC0
            | 0x0AC9
            | 0x0ACB..=0x0ACC
            | 0x0B01..=0x0B03
            | 0x0B3E..=0x0B40
            | 0x0B47..=0x0B48
            | 0x0B4B..=0x0B4C
            | 0x0B57
            | 0x0BBE..=0x0BBF
            | 0x0BC1..=0x0BC2
            | 0x0BC6..=0x0BC8
            | 0x0BCA..=0x0BCC
            | 0x0BD7
            | 0x0C01..=0x0C04
            | 0x0C82..=0x0C83
            | 0x0CBE
            | 0x0CC0..=0x0CC4
            | 0x0CC7..=0x0CC8
            | 0x0CCA..=0x0CCB
            | 0x0CD5..=0x0CD6
            | 0x0D02..=0x0D03
            | 0x0D3E..=0x0D40
            | 0x0D46..=0x0D48
            | 0x0D4A..=0x0D4C
            | 0x0D57
            | 0x0D82..=0x0D83
            | 0x0DCF..=0x0DD1
            | 0x0DD8..=0x0DDF
            | 0x0DF2..=0x0DF3
            | 0x0E33
    )
}
