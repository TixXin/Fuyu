use app_kit::{Lang, Radius, Size, Theme, smaller, unit};
use app_render::{Page, PagePicture};
use gpui::{
    AnyElement, App, AvailableSpace, Entity, InteractiveElement, IntoElement, ParentElement,
    Pixels, Role, StatefulInteractiveElement, Styled, Window, canvas, div, point, prelude::FluentBuilder, px, size,
};

pub(super) enum Preview {
    Current(Entity<Page>),
    Last(PagePicture),
}

impl Preview {
    pub(super) fn element(self, window: &mut Window, cx: &mut App) -> Option<AnyElement> {
        let picture = match self {
            Self::Current(page) => return Page::picture_of(&page, window, cx),
            Self::Last(picture) => picture,
        };
        let frame = canvas(
            move |bounds, window, cx| {
                let mut child = last_frame(picture, bounds.size, window, &Theme::of(cx));
                child.prepaint_as_root(bounds.origin, bounds.size.map(AvailableSpace::Definite), window, cx);
                child
            },
            |_, mut child, window, cx| child.paint(window, cx),
        );
        Some(frame.size_full().into_any_element())
    }
}

fn last_frame(picture: PagePicture, room: gpui::Size<Pixels>, window: &Window, theme: &Theme) -> AnyElement {
    if room.width <= px(0.0) || room.height <= px(0.0) {
        return div().into_any_element();
    }
    let (full, short) = match theme.lang {
        Lang::Zh => ("上次画面", "上次"),
        Lang::En => ("Last preview", "Last"),
    };
    let rem = window.rem_size();
    let normal = rem / f32::from(unit(1.0).to_pixels(rem)).max(f32::EPSILON);
    let compact = room.height * 0.25;
    let font = theme.text_size(Size::Xs).to_pixels(normal).min(compact.max(px(11.0)));
    let line = theme.line_height(Size::Xs).to_pixels(normal);
    let gap = (theme.space(Size::Xs).to_pixels(normal) * 0.5).min(room.height * 0.02);
    let run = window.text_style().to_run(full.len());
    let width = window.text_system().layout_line(full, font, &[run], None).width;
    let text = if width + gap <= room.width { full } else { short };
    let height = window.pixel_snap(line.min(compact.max(font * 1.15))).min(room.height);
    let label = div()
        .id("last-preview")
        .role(Role::Label)
        .aria_label(full)
        .flex_none()
        .w_full()
        .h(height)
        .overflow_hidden()
        .rounded(theme.radius(Radius::Small).to_pixels(normal))
        .bg(theme.colors.popup)
        .text_color(theme.colors.text)
        .text_size(font)
        .line_height(height)
        .text_center()
        .whitespace_nowrap()
        .child(text);
    let available = (room.height - height - gap).max(px(0.0));
    div()
        .size_full()
        .flex()
        .flex_col()
        .justify_between()
        .overflow_hidden()
        .when(available > px(0.0), |frame| {
            frame.child(div().flex_none().w_full().h(available).overflow_hidden().child(fitted_picture(picture)))
        })
        .child(label)
        .into_any_element()
}

fn fitted_picture(picture: PagePicture) -> impl IntoElement {
    canvas(
        move |bounds, window, cx| {
            if bounds.size.width <= px(0.0) || bounds.size.height <= px(0.0) {
                return None;
            }
            let space = |width| size(AvailableSpace::Definite(width), AvailableSpace::MaxContent);
            let mut page = picture.element(window, cx);
            let mut drawn = page.layout_as_root(space(bounds.size.width), window, cx);
            if drawn.height > bounds.size.height {
                let share = bounds.size.height / drawn.height;
                page = smaller(share, picture.element(window, cx)).into_any_element();
                drawn = page.layout_as_root(space(bounds.size.width * share), window, cx);
            }
            let x = bounds.right() - drawn.width;
            let y = bounds.top().min(bounds.bottom() - drawn.height);
            page.prepaint_at(point(x, y), window, cx);
            Some(page)
        },
        |_, page, window, cx| {
            if let Some(mut page) = page {
                page.paint(window, cx);
            }
        },
    ).size_full()
}
