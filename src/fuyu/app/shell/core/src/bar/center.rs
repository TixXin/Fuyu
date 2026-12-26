pub const COEXIST_MIN_BAR_WIDTH: f64 = 440.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CenterConflict {
    Hide,
    Left,
    Right,
    #[default]
    Coexist,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CenterRules {
    pub notch: bool,
    pub interrupted: bool,
    pub has_main_line: bool,
    pub conflict: CenterConflict,
    pub coexist_fits: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Zones<Item> {
    pub left: Vec<Item>,
    pub center: Vec<Item>,
    pub right: Vec<Item>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CenterPlan<Item> {
    pub zones: Zones<Item>,
    pub coexist: bool,
}

pub fn place_center<Item>(rules: CenterRules, zones: Zones<Item>) -> CenterPlan<Item> {
    let Zones {
        mut left,
        mut center,
        mut right,
    } = zones;
    let mut coexist = false;
    if rules.notch {
        center.append(&mut right);
        right = std::mem::take(&mut center);
    } else if !center.is_empty() {
        if rules.interrupted {
            center.clear();
        } else if rules.has_main_line {
            match rules.conflict {
                CenterConflict::Hide => center.clear(),
                CenterConflict::Left => left.append(&mut center),
                CenterConflict::Coexist if rules.coexist_fits => coexist = true,
                CenterConflict::Right | CenterConflict::Coexist => {
                    center.append(&mut right);
                    right = std::mem::take(&mut center);
                }
            }
        }
    }
    CenterPlan {
        zones: Zones {
            left,
            center,
            right,
        },
        coexist,
    }
}
