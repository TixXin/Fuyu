use serde::{Deserialize, Serialize};

pub const MAX_CHAIN: usize = 6;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Atom {
    F,
    M,
    H,
    W,
    Ob,
    Lb,
    Os,
    Ls,
    S,
    D,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Gender {
    #[default]
    Male,
    Female,
}

pub const ATOMS: [Atom; 10] = [
    Atom::F,
    Atom::M,
    Atom::H,
    Atom::W,
    Atom::Ob,
    Atom::Lb,
    Atom::Os,
    Atom::Ls,
    Atom::S,
    Atom::D,
];

impl Atom {
    pub const fn code(self) -> &'static str {
        match self {
            Self::F => "f",
            Self::M => "m",
            Self::H => "h",
            Self::W => "w",
            Self::Ob => "ob",
            Self::Lb => "lb",
            Self::Os => "os",
            Self::Ls => "ls",
            Self::S => "s",
            Self::D => "d",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        ATOMS.into_iter().find(|atom| atom.code() == code)
    }

    pub const fn gender(self) -> Gender {
        match self {
            Self::F | Self::H | Self::Ob | Self::Lb | Self::S => Gender::Male,
            Self::M | Self::W | Self::Os | Self::Ls | Self::D => Gender::Female,
        }
    }

    pub const fn is_sibling(self) -> bool {
        matches!(self, Self::Ob | Self::Lb | Self::Os | Self::Ls)
    }

    pub const fn is_older_sibling(self) -> bool {
        matches!(self, Self::Ob | Self::Os)
    }

    pub const fn label(self, is_zh: bool) -> &'static str {
        match (is_zh, self) {
            (true, Self::F) => "爸爸",
            (true, Self::M) => "妈妈",
            (true, Self::H) => "老公",
            (true, Self::W) => "老婆",
            (true, Self::Ob) => "哥哥",
            (true, Self::Lb) => "弟弟",
            (true, Self::Os) => "姐姐",
            (true, Self::Ls) => "妹妹",
            (true, Self::S) => "儿子",
            (true, Self::D) => "女儿",
            (false, Self::F) => "Father",
            (false, Self::M) => "Mother",
            (false, Self::H) => "Husband",
            (false, Self::W) => "Wife",
            (false, Self::Ob) => "Older bro",
            (false, Self::Lb) => "Younger bro",
            (false, Self::Os) => "Older sis",
            (false, Self::Ls) => "Younger sis",
            (false, Self::S) => "Son",
            (false, Self::D) => "Daughter",
        }
    }
}

impl Gender {
    pub const fn id(self) -> &'static str {
        match self {
            Self::Male => "male",
            Self::Female => "female",
        }
    }

    pub fn from_id(id: &str) -> Self {
        if id == "female" { Self::Female } else { Self::Male }
    }
}

pub fn parse_chain(raw: &str) -> Vec<Atom> {
    raw.split('-')
        .filter_map(Atom::from_code)
        .take(MAX_CHAIN)
        .collect()
}

pub fn join_chain(chain: &[Atom]) -> String {
    chain.iter().map(|atom| atom.code()).collect::<Vec<_>>().join("-")
}

pub fn holder_gender(chain: &[Atom], me: Gender) -> Gender {
    chain.last().map_or(me, |atom| atom.gender())
}

pub fn can_append(chain: &[Atom], atom: Atom, me: Gender) -> bool {
    if chain.len() >= MAX_CHAIN {
        return false;
    }
    let holder = holder_gender(chain, me);
    !matches!((atom, holder), (Atom::H, Gender::Male) | (Atom::W, Gender::Female))
}

fn older_younger(male: bool, holder: Gender, holder_counts: Gender) -> Vec<Vec<Atom>> {
    let mut options = if male {
        vec![vec![Atom::Ob], vec![Atom::Lb]]
    } else {
        vec![vec![Atom::Os], vec![Atom::Ls]]
    };
    if holder == holder_counts {
        options.push(Vec::new());
    }
    options
}

fn pair_rule(x: Atom, y: Atom, holder: Gender) -> Option<Vec<Vec<Atom>>> {
    if x.is_sibling() && matches!(y, Atom::F | Atom::M) {
        return Some(vec![vec![y]]);
    }
    if matches!(x, Atom::S | Atom::D) && y == Atom::F {
        return Some(if holder == Gender::Male { vec![vec![]] } else { vec![vec![Atom::H]] });
    }
    if matches!(x, Atom::S | Atom::D) && y == Atom::M {
        return Some(if holder == Gender::Female { vec![vec![]] } else { vec![vec![Atom::W]] });
    }
    if x == Atom::F && y == Atom::W {
        return Some(vec![vec![Atom::M]]);
    }
    if x == Atom::M && y == Atom::H {
        return Some(vec![vec![Atom::F]]);
    }
    if (x == Atom::H && y == Atom::W) || (x == Atom::W && y == Atom::H) {
        return Some(vec![vec![]]);
    }
    if matches!(x, Atom::F | Atom::M) && y == Atom::S {
        return Some(older_younger(true, holder, Gender::Male));
    }
    if matches!(x, Atom::F | Atom::M) && y == Atom::D {
        return Some(older_younger(false, holder, Gender::Female));
    }
    if matches!(x, Atom::S | Atom::D) && y.is_sibling() {
        let child = if y.gender() == Gender::Male { Atom::S } else { Atom::D };
        return Some(vec![vec![child]]);
    }
    if matches!(x, Atom::H | Atom::W) && matches!(y, Atom::S | Atom::D) {
        return Some(vec![vec![y]]);
    }
    if x.is_sibling() && y.is_sibling() {
        let x_older = x.is_older_sibling();
        let y_older = y.is_older_sibling();
        let male = y.gender() == Gender::Male;
        if x_older == y_older {
            let pick = match (male, y_older) {
                (true, true) => Atom::Ob,
                (true, false) => Atom::Lb,
                (false, true) => Atom::Os,
                (false, false) => Atom::Ls,
            };
            return Some(vec![vec![pick]]);
        }
        let target_gender = if male { Gender::Male } else { Gender::Female };
        return Some(older_younger(male, holder, target_gender));
    }
    None
}

fn reduce_once(chain: &[Atom], me: Gender) -> Option<Vec<Vec<Atom>>> {
    for i in 0..chain.len().saturating_sub(1) {
        let holder = holder_gender(&chain[..i], me);
        if let Some(middles) = pair_rule(chain[i], chain[i + 1], holder) {
            return Some(
                middles
                    .into_iter()
                    .map(|mid| {
                        let mut next = Vec::with_capacity(chain.len() + mid.len());
                        next.extend_from_slice(&chain[..i]);
                        next.extend(mid);
                        next.extend_from_slice(&chain[i + 2..]);
                        next
                    })
                    .collect(),
            );
        }
    }
    None
}

pub fn normalize(chain: &[Atom], me: Gender) -> Vec<Vec<Atom>> {
    let mut seen_keys = Vec::new();
    let mut done = Vec::new();
    let mut pending = vec![chain.to_vec()];
    for _ in 0..64 {
        if pending.is_empty() {
            break;
        }
        let mut next = Vec::new();
        for item in pending {
            if let Some(reduced) = reduce_once(&item, me) {
                next.extend(reduced);
            } else {
                let key = join_chain(&item);
                if let Some(pos) = seen_keys.iter().position(|k| k == &key) {
                    done[pos] = item;
                } else {
                    seen_keys.push(key);
                    done.push(item);
                }
            }
        }
        pending = next;
    }
    done
}

fn inverse(atom: Atom, holder: Gender) -> Atom {
    let male = holder == Gender::Male;
    match atom {
        Atom::F | Atom::M => if male { Atom::S } else { Atom::D },
        Atom::S | Atom::D => if male { Atom::F } else { Atom::M },
        Atom::H => Atom::W,
        Atom::W => Atom::H,
        Atom::Ob | Atom::Os => if male { Atom::Lb } else { Atom::Ls },
        Atom::Lb | Atom::Ls => if male { Atom::Ob } else { Atom::Os },
    }
}

pub fn reverse_chain(chain: &[Atom], me: Gender) -> (Vec<Atom>, Gender) {
    let mut out = Vec::with_capacity(chain.len());
    for i in (0..chain.len()).rev() {
        out.push(inverse(chain[i], holder_gender(&chain[..i], me)));
    }
    (out, holder_gender(chain, me))
}

fn lookup_zh(key: &str) -> Option<&'static str> {
    let direct = match key {
        "" => "自己",
        "f" => "爸爸",
        "m" => "妈妈",
        "h" => "老公",
        "w" => "老婆",
        "ob" => "哥哥",
        "lb" => "弟弟",
        "os" => "姐姐",
        "ls" => "妹妹",
        "s" => "儿子",
        "d" => "女儿",
        "f-f" => "爷爷",
        "f-m" => "奶奶",
        "m-f" => "外公",
        "m-m" => "外婆",
        "f-f-f" => "曾祖父",
        "f-f-m" => "曾祖母",
        "f-m-f" => "曾外祖父",
        "f-m-m" => "曾外祖母",
        "m-f-f" => "外曾祖父",
        "m-f-m" => "外曾祖母",
        "m-m-f" => "外曾外祖父",
        "m-m-m" => "外曾外祖母",
        "f-ob" => "伯父",
        "f-lb" => "叔叔",
        "f-os" => "姑妈",
        "f-ls" => "姑姑",
        "f-ob-w" => "伯母",
        "f-lb-w" => "婶婶",
        "f-os-h" | "f-ls-h" => "姑父",
        "m-ob" | "m-lb" => "舅舅",
        "m-os" => "姨妈",
        "m-ls" => "小姨",
        "m-ob-w" | "m-lb-w" => "舅妈",
        "m-os-h" | "m-ls-h" => "姨父",
        "f-f-ob" => "伯祖父",
        "f-f-lb" => "叔祖父",
        "f-f-os" | "f-f-ls" => "姑奶奶",
        "f-f-ob-w" => "伯祖母",
        "f-f-lb-w" => "叔祖母",
        "f-m-ob" | "f-m-lb" => "舅爷爷",
        "f-m-os" | "f-m-ls" => "姨奶奶",
        "m-f-ob" => "伯外公",
        "m-f-lb" => "叔外公",
        "m-f-os" | "m-f-ls" => "姑婆",
        "m-m-ob" | "m-m-lb" => "舅外公",
        "m-m-os" | "m-m-ls" => "姨婆",
        "ob-w" => "嫂子",
        "lb-w" => "弟媳",
        "os-h" => "姐夫",
        "ls-h" => "妹夫",
        "ob-s" | "lb-s" | "h-ob-s" | "h-lb-s" => "侄子",
        "ob-d" | "lb-d" | "h-ob-d" | "h-lb-d" => "侄女",
        "os-s" | "ls-s" | "h-os-s" | "h-ls-s" => "外甥",
        "os-d" | "ls-d" | "h-os-d" | "h-ls-d" => "外甥女",
        "ob-s-w" | "lb-s-w" => "侄媳妇",
        "ob-d-h" | "lb-d-h" => "侄女婿",
        "os-s-w" | "ls-s-w" => "外甥媳妇",
        "os-d-h" | "ls-d-h" => "外甥女婿",
        "ob-s-s" | "lb-s-s" => "侄孙",
        "ob-s-d" | "lb-s-d" => "侄孙女",
        "s-w" => "儿媳",
        "d-h" => "女婿",
        "s-s" => "孙子",
        "s-d" => "孙女",
        "d-s" => "外孙",
        "d-d" => "外孙女",
        "s-s-w" => "孙媳妇",
        "s-d-h" => "孙女婿",
        "d-s-w" => "外孙媳妇",
        "d-d-h" => "外孙女婿",
        "s-s-s" => "曾孙",
        "s-s-d" => "曾孙女",
        "d-s-s" => "外曾孙",
        "d-s-d" => "外曾孙女",
        "s-w-f" | "d-h-f" => "亲家公",
        "s-w-m" | "d-h-m" => "亲家母",
        "w-f" => "岳父",
        "w-m" => "岳母",
        "w-f-f" => "太岳父",
        "w-f-m" => "太岳母",
        "w-ob" => "大舅子",
        "w-lb" => "小舅子",
        "w-os" => "大姨子",
        "w-ls" => "小姨子",
        "w-ob-w" => "舅嫂",
        "w-lb-w" => "舅弟媳",
        "w-os-h" | "w-ls-h" => "连襟",
        "w-ob-s" | "w-lb-s" => "内侄",
        "w-ob-d" | "w-lb-d" => "内侄女",
        "w-os-s" | "w-ls-s" => "姨甥",
        "w-os-d" | "w-ls-d" => "姨甥女",
        "h-f" => "公公",
        "h-m" => "婆婆",
        "h-f-f" => "太公",
        "h-f-m" => "太婆",
        "h-ob" => "大伯子",
        "h-lb" => "小叔子",
        "h-os" => "大姑子",
        "h-ls" => "小姑子",
        "h-ob-w" | "h-lb-w" => "妯娌",
        "h-os-h" => "大姑姐夫",
        "h-ls-h" => "小姑妹夫",
        _ => "",
    };
    if !direct.is_empty() {
        return Some(direct);
    }
    match key {
        "f-ob-s" | "f-lb-s" => Some("堂哥 / 堂弟"),
        "f-ob-d" | "f-lb-d" => Some("堂姐 / 堂妹"),
        "f-os-s" | "f-ls-s" | "m-ob-s" | "m-lb-s" | "m-os-s" | "m-ls-s" => Some("表哥 / 表弟"),
        "f-os-d" | "f-ls-d" | "m-ob-d" | "m-lb-d" | "m-os-d" | "m-ls-d" => Some("表姐 / 表妹"),
        _ => None,
    }
}

fn lookup_en(key: &str) -> Option<&'static str> {
    let direct = match key {
        "" => "You",
        "f" => "Father",
        "m" => "Mother",
        "h" => "Husband",
        "w" => "Wife",
        "ob" => "Older brother",
        "lb" => "Younger brother",
        "os" => "Older sister",
        "ls" => "Younger sister",
        "s" => "Son",
        "d" => "Daughter",
        "f-f" => "Grandfather (paternal)",
        "f-m" => "Grandmother (paternal)",
        "m-f" => "Grandfather (maternal)",
        "m-m" => "Grandmother (maternal)",
        "f-ob" => "Uncle (father's older brother)",
        "f-lb" => "Uncle (father's younger brother)",
        "f-os" | "f-ls" => "Aunt (father's sister)",
        "m-ob" | "m-lb" => "Uncle (mother's brother)",
        "m-os" | "m-ls" => "Aunt (mother's sister)",
        "ob-w" | "lb-w" => "Sister-in-law",
        "os-h" | "ls-h" => "Brother-in-law",
        "ob-s" | "lb-s" | "os-s" | "ls-s" => "Nephew",
        "ob-d" | "lb-d" | "os-d" | "ls-d" => "Niece",
        "s-w" => "Daughter-in-law",
        "d-h" => "Son-in-law",
        "s-s" | "d-s" => "Grandson",
        "s-d" | "d-d" => "Granddaughter",
        "w-f" | "h-f" => "Father-in-law",
        "w-m" | "h-m" => "Mother-in-law",
        _ => "",
    };
    if !direct.is_empty() {
        return Some(direct);
    }
    match key {
        "f-ob-s" | "f-lb-s" | "f-ob-d" | "f-lb-d" | "f-os-s" | "f-ls-s" | "f-os-d" | "f-ls-d"
        | "m-ob-s" | "m-lb-s" | "m-ob-d" | "m-lb-d" | "m-os-s" | "m-ls-s" | "m-os-d"
        | "m-ls-d" => Some("Cousin"),
        _ => None,
    }
}

pub fn lookup_title(key: &str, is_zh: bool) -> Option<&'static str> {
    if is_zh { lookup_zh(key) } else { lookup_en(key) }
}

pub fn describe_chain(chain: &[Atom], is_zh: bool) -> String {
    if chain.is_empty() {
        return if is_zh { "自己".to_owned() } else { "You".to_owned() };
    }
    if is_zh {
        let joined: Vec<&str> = chain.iter().map(|atom| atom.label(true)).collect();
        format!("我的{}", joined.join("的"))
    } else {
        let mut parts = vec!["Your".to_owned()];
        parts.extend(chain.iter().map(|atom| atom.label(false).to_lowercase()));
        parts.join(" → ")
    }
}

pub fn solve(chain: &[Atom], me: Gender, is_zh: bool) -> Vec<String> {
    let forms = normalize(chain, me);
    let mut titles = Vec::new();
    for form in forms {
        let key = join_chain(&form);
        let raw = lookup_title(&key, is_zh)
            .map(str::to_owned)
            .unwrap_or_else(|| describe_chain(&form, is_zh));
        for part in raw.split(" / ") {
            if !titles.iter().any(|known| known == part) {
                titles.push(part.to_owned());
            }
        }
    }
    titles
}
