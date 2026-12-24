use super::fit::{FitInput, fit_stage};
use super::hit::shown_area;
use super::notch::{AutoForm, notch_shown, resolve_auto_form, shown_auto_form, under_menu_bar};
use super::screens::{Screen, chosen_screen, position_to_save, settle, to_save_again, widened};
use super::side::is_outer_edge;
use super::size::stage_size_for;
use super::state::Stage;
use super::taskbar::on_bar;
use super::types::{Area, Edge, Position, Rect};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    pub screen: usize,
    pub size: (f64, f64),
    pub window: Rect,
    pub island: Area,
    pub moves: bool,
    pub on_taskbar: bool,
    pub auto_form: Option<AutoForm>,
    pub save: Option<Position>,
    pub stage: Stage,
}

impl Placement {
    pub fn island_on_screen(&self) -> Area {
        let island = self.island;
        Area {
            left: island.left + f64::from(self.window.left),
            top: island.top + f64::from(self.window.top),
            ..island
        }
    }
}

pub fn place(stage: &Stage, screens: &[Screen], primary: usize) -> Option<Placement> {
    let size = stage_size_for(&settle(stage, screens));
    place_sized(stage, screens, primary, size)
}

pub fn place_sized(
    stage: &Stage,
    screens: &[Screen],
    primary: usize,
    size: (f64, f64),
) -> Option<Placement> {
    if stage.dragging {
        return size_while_dragging(stage, screens, primary, size);
    }
    let settled = widened(&settle(stage, screens), screens, size.0);
    let index = chosen_screen(&settled, screens, primary)?;
    let screen = screens[index];
    let formed = resolve_auto_form(&settled, screen.notch.is_some());
    let stage_px = (
        (size.0 * screen.scale).round() as i32,
        (size.1 * screen.scale).round() as i32,
    );
    let bar = on_bar(&formed, screen.scale, stage_px);
    let fit = fit_stage(
        &formed,
        &FitInput {
            screen,
            under_menu_bar: under_menu_bar(&settled, &screen),
            notch: notch_shown(&formed, &screen),
            top_is_outer: is_outer_edge(Edge::Top, &screen, screens),
            bottom_is_outer: is_outer_edge(Edge::Bottom, &screen, screens),
            size,
            on_taskbar: bar.origin,
        },
    );
    let mut placed = fit.applied_to(&settled);
    placed.taskbar.panel = bar.panel;
    Some(Placement {
        screen: index,
        size,
        window: fit.window,
        island: island_inside(fit.window, &placed),
        moves: true,
        on_taskbar: bar.origin.is_some(),
        auto_form: shown_auto_form(&formed),
        save: to_save_again(stage, &placed)
            .map(|position| position_to_save(position, size.0, screen.scale)),
        stage: placed,
    })
}

fn size_while_dragging(
    stage: &Stage,
    screens: &[Screen],
    primary: usize,
    size: (f64, f64),
) -> Option<Placement> {
    let index = chosen_screen(stage, screens, primary)?;
    let screen = screens[index];
    let held = Stage {
        stage_width: size.0,
        ..*stage
    };
    let origin = stage
        .position
        .map_or((screen.work.left, screen.work.top), |position| {
            (
                position.x - stage.drag_shift.0,
                position.y - stage.drag_shift.1,
            )
        });
    let px = |length: f64| (length * screen.scale).round() as i32;
    let window = Rect::new(origin.0, origin.1, px(size.0), px(size.1));
    Some(Placement {
        screen: index,
        size,
        window,
        island: island_inside(window, &held),
        moves: false,
        on_taskbar: false,
        auto_form: shown_auto_form(&resolve_auto_form(stage, screen.notch.is_some())),
        save: None,
        stage: held,
    })
}

fn island_inside(window: Rect, stage: &Stage) -> Area {
    shown_area(
        Rect {
            left: 0,
            top: 0,
            ..window
        }
        .into(),
        stage,
    )
}
