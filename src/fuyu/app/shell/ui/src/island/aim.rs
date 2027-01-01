use app_kit::Motion;
use app_shell_core::motion::{
    preset::Direction,
    shape::{Frame, Morph, Shape},
};

use super::{Face, Island};
use crate::timing;

impl Island {
    pub(super) fn aim(
        &mut self,
        card_height: Option<f64>,
        lengths: &Motion,
        reduced: bool,
        now: f64,
    ) -> Frame {
        let face = self.wanted_face();
        let radii = match face {
            Face::Panel => self.settings.panel_radii().map(|radius| radius * self.panel_scale()),
            Face::Peek => self.settings.peek_radii().map(|radius| radius * self.settings.collapsed_scale),
            _ => self.settings.bar_radii().map(|radius| radius * self.settings.collapsed_scale),
        };
        let bar_height = self.bar_height();
        let (width, height) = self.bar_size();
        let bar = Shape {
            width,
            height,
            radii: match self.lines.notch() {
                Some(notch) => [notch.bottom_radius(false); 4],
                None => self.settings.bar_radii().map(|radius| (radius * self.settings.collapsed_scale).min(bar_height / 2.0)),
            },
        };
        let target = match face {
            Face::Strip => Frame::bare(self.strip(radii)),
            Face::Bar => Frame::collapsed(bar),
            Face::Peek => {
                let (peek_width, peek_height) = self.peek_size();
                Frame::peek(Shape {
                    width: peek_width,
                    height: peek_height,
                    radii,
                })
            }
            Face::Card => {
                let shape = Shape {
                    width: crate::banner::WIDTH.max(self.bare_width),
                    height: card_height.unwrap_or(bar_height),
                    radii,
                };
                if self.keeps_bar_over_card() { Frame::peek(shape) } else { Frame::expanded(shape) }
            }
            Face::Panel => {
                let panel = self.panel_size();
                Frame::expanded(Shape {
                    width: panel.width,
                    height: panel.height,
                    radii,
                })
            }
        };
        let mut motion = self.settings.motion;
        motion.reduced |= reduced || self.power() == app_shell_core::settings::PowerMode::Saver;
        let slides = matches!(
            (self.face, face),
            (Face::Bar, Face::Strip) | (Face::Strip, Face::Bar)
        );
        let grows = self.lines.grew(self.row_height() > 0.0);
        let direction = match (self.face, face) {
            (Face::Bar, Face::Bar) if grows => Direction::Open,
            (Face::Bar, Face::Strip) => Direction::Open,
            (_, Face::Bar | Face::Strip)
            | (Face::Panel, Face::Card | Face::Peek)
            | (Face::Card, Face::Peek) => Direction::Close,
            _ => Direction::Open,
        };
        let settles = motion.reduced && (self.face, face) == (Face::Bar, Face::Bar);
        let timing = if settles {
            super::lines::at_once()
        } else if slides || (self.face == face && face == Face::Strip) {
            timing::slide(&motion, lengths)
        } else {
            timing::turn(&motion, lengths, direction)
        };
        if self.resizing() {
            self.morph = None;
        }
        let morph = self.morph.get_or_insert_with(|| Morph::still(target));
        let big = matches!(face, Face::Peek | Face::Card | Face::Panel);
        let full = matches!(face, Face::Card | Face::Panel);
        let shows_other = full && face != self.big && morph.at(now).expanded > 0.0;
        morph.turn(target, timing, direction, now);
        if shows_other {
            morph.swap_expanded(timing::turn(&motion, lengths, Direction::Open), now);
        }
        self.face = face;
        if big {
            self.big = face;
        }
        morph.at(now)
    }
}
