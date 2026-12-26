use fuyu_plugin::view::{
    Align, Columns, Control, EmptyKind, Field, List, Look, Node, Opt, Radius, Section, Size, Tone,
    badge, button, column, empty, form, icon, image, row, row_item, text,
};
use fuyu_plugin::{Env, Point, Surface};

use crate::config::{Choice, Config, Pattern, center_height, center_width, pet_display_width};
use crate::mood::CenterMood;
use crate::pets::{ChoiceLabels, PetChoicesState, PetEntry, PetSource, build_pet_options};
use crate::{Act, CenterPattern, Notice, PETS_LIST, ScanState};

const NARROW_WIDTH: u32 = 420;

fn mood_tone(mood: CenterMood) -> Tone {
    match mood {
        CenterMood::Waiting => Tone::Warn,
        CenterMood::Running | CenterMood::Compacting => Tone::Accent,
        CenterMood::Failed | CenterMood::Stale => Tone::Danger,
        CenterMood::Done => Tone::Good,
        CenterMood::Sleep | CenterMood::Idle => Tone::Dim,
    }
}

fn source_label(source: PetSource, env: &Env) -> &str {
    match source {
        PetSource::App => env.t("pets.app"),
        PetSource::Codex => env.t("pets.codex"),
        PetSource::Plugin => env.t("pets.plugin"),
    }
}

fn active_pet<'a>(state: &'a CenterPattern, pet_id: &str) -> Option<&'a PetEntry> {
    state
        .pets
        .iter()
        .find(|pet| pet.id == pet_id)
        .or_else(|| state.pets.iter().find(|pet| pet.id.eq_ignore_ascii_case(pet_id)))
}

pub fn surface(state: &CenterPattern, surface: &Surface, env: &Env) -> Node {
    match surface.point {
        Point::Center => center(state, env),
        _ => manage(state, env),
    }
}

pub fn center(state: &CenterPattern, env: &Env) -> Node {
    let config = state.config(env);
    let mood = state.center_mood(env);
    let mood_text = env.t(mood.text_key());

    match config.choice() {
        Choice::Builtin(pattern) => {
            let height = center_height(pattern, config.size);
            let width = center_width(pattern, config.size);
            let label = env.tf(
                "center.label",
                &[("pattern", &env.t(pattern.text_key())), ("mood", &mood_text)],
            );
            image(pattern.asset(mood), label)
                .width(width)
                .tallest(height)
                .contain()
                .into()
        }
        Choice::Pet(pet_id) => {
            if state.is_pet_loading(&pet_id) {
                return row(Vec::<Node>::new()).into();
            }
            if let Some(blob_id) = state.ready_blob(&pet_id) {
                let height = center_height(Pattern::Pet, config.size);
                let width = pet_display_width(height);
                let pet_name = active_pet(state, &pet_id)
                    .map(|pet| pet.display_name.as_str())
                    .unwrap_or(pet_id.as_str());
                let label = env.tf("center.petLabel", &[("name", &pet_name), ("mood", &mood_text)]);
                image(format!("blob:{blob_id}"), label)
                    .width(width)
                    .tallest(height)
                    .contain()
                    .into()
            } else {
                let height = center_height(Pattern::Eyes, config.size);
                let width = center_width(Pattern::Eyes, config.size);
                let label = env.tf("center.fallback", &[("mood", &mood_text)]);
                image(Pattern::Eyes.asset(mood), label)
                    .width(width)
                    .tallest(height)
                    .contain()
                    .into()
            }
        }
    }
}

fn preview_card(state: &CenterPattern, config: &Config, env: &Env) -> Node {
    let extended = state.extended_mood(env);
    let mood = extended.to_center();
    let mood_text = env.t(extended.text_key());
    let narrow = env.frame().width > 0 && env.frame().width < NARROW_WIDTH;

    let (visual, caption, note): (Node, String, Option<(String, Tone)>) = match config.choice() {
        Choice::Builtin(pattern) => {
            let pattern_name = env.t(pattern.text_key());
            let label = env.tf("center.label", &[("pattern", &pattern_name), ("mood", &mood_text)]);
            let pic = image(pattern.asset(mood), label)
                .width(48)
                .tallest(40)
                .contain()
                .radius(Radius::Small)
                .into();
            let line = env.tf("preview.current", &[("pattern", &pattern_name), ("size", &config.size)]);
            (pic, line, None)
        }
        Choice::Pet(pet_id) => {
            if state.is_pet_loading(&pet_id) {
                let pic = icon("loader").size(Size::L).tone(Tone::Dim).spin().into();
                let line = env.tf("preview.petCurrent", &[("name", &pet_id), ("size", &config.size)]);
                let hint = env.tf("preview.loadingNote", &[("id", &pet_id)]);
                (pic, line, Some((hint, Tone::Dim)))
            } else if let Some(blob_id) = state.ready_blob(&pet_id) {
                let pet_name = active_pet(state, &pet_id)
                    .map(|pet| pet.display_name.as_str())
                    .unwrap_or(pet_id.as_str());
                let label = env.tf("center.petLabel", &[("name", &pet_name), ("mood", &mood_text)]);
                let pic = image(format!("blob:{blob_id}"), label)
                    .width(40)
                    .tallest(44)
                    .contain()
                    .radius(Radius::Small)
                    .into();
                let line = env.tf("preview.petCurrent", &[("name", &pet_name), ("size", &config.size)]);
                (pic, line, None)
            } else {
                let label = env.tf("center.fallback", &[("mood", &mood_text)]);
                let pic = image(Pattern::Eyes.asset(mood), label)
                    .width(48)
                    .tallest(40)
                    .contain()
                    .radius(Radius::Small)
                    .into();
                let line = env.tf("preview.petCurrent", &[("name", &pet_id), ("size", &config.size)]);
                let warning = if state.is_pet_broken(&pet_id) {
                    env.tf("preview.brokenNote", &[("id", &pet_id)])
                } else {
                    env.tf("preview.fallbackNote", &[("id", &pet_id)])
                };
                (pic, line, Some((warning, Tone::Warn)))
            }
        }
    };

    let mood_badge = badge(mood_text).tone(mood_tone(mood));
    let info = column([
        Node::from(text(caption).bold()),
        row([Node::from(mood_badge)]).gap(Size::Xs).into(),
    ])
    .gap(Size::Xs)
    .grow();

    let header: Node = if narrow {
        column([visual, info.into()]).gap(Size::S).into()
    } else {
        row([visual, info.into()]).gap(Size::M).align(Align::Center).into()
    };

    let mut body = column([header]).gap(Size::S).padded().card().title(env.t("preview.title"));
    if let Some((warning, tone)) = note {
        body = body.push(text(warning).tone(tone).size(Size::S));
    }
    if let Some(Notice::Rescanned(count)) = &state.notice {
        body = body.push(text(env.tf("form.rescanned", &[("count", count)])).tone(Tone::Good).size(Size::S));
    }
    body.into()
}

fn pet_choices_state(state: &CenterPattern) -> PetChoicesState<'_> {
    match &state.scan_state {
        ScanState::Idle | ScanState::Scanning => PetChoicesState::Loading,
        ScanState::Failed(_) => PetChoicesState::Failed,
        ScanState::Ready => PetChoicesState::Ready(&state.pets),
    }
}

fn controls_form(state: &CenterPattern, config: &Config, env: &Env) -> Node {
    let pattern_options: Vec<Opt> = Pattern::ALL
        .into_iter()
        .map(|pattern| Opt::new(pattern.id(), env.t(pattern.text_key())))
        .collect();

    let labels = ChoiceLabels {
        unset: env.t("pets.unset"),
        none: env.t("pets.none"),
        failed: env.t("pets.failed"),
        loading: env.t("pets.loading"),
        app: env.t("pets.app"),
    };
    let pet_opts: Vec<Opt> = build_pet_options(pet_choices_state(state), &config.pet, &labels, |id| {
        env.tf("pets.missing", &[("id", &id)])
    })
    .into_iter()
    .map(|option| Opt::new(option.value, option.label))
    .collect();

    let mut pet_field = Field::new(
        "pet",
        env.t("form.pet"),
        Control::Select {
            options: pet_opts,
            value: config.pet.clone(),
        },
    );
    if matches!(state.scan_state, ScanState::Scanning) {
        pet_field.disabled = env.t("pets.loading").to_owned();
    }

    let appearance = Section {
        title: env.t("form.appearance").to_owned(),
        hint: env.t("form.appearanceHint").to_owned(),
        rows: vec![
            Field::new(
                "pattern",
                env.t("form.pattern"),
                Control::Choice {
                    options: pattern_options,
                    value: config.pattern.id().to_owned(),
                },
            ),
            pet_field,
            Field::new(
                "size",
                env.t("form.size"),
                Control::Slider {
                    value: f64::from(config.size),
                    min: 16.0,
                    max: 30.0,
                    step: 1.0,
                    bind: String::new(),
                },
            ),
            Field::new("nightDoze", env.t("form.nightDoze"), Control::Toggle(config.night_doze)),
        ],
    };

    let (status_text, status_tone) = match &state.scan_state {
        ScanState::Idle | ScanState::Scanning => (env.t("pets.loading").to_owned(), Tone::Dim),
        ScanState::Failed(why) => (env.tf("pets.failedHint", &[("why", why)]), Tone::Danger),
        ScanState::Ready => (env.tf("form.foundCount", &[("count", &state.pets.len())]), Tone::Plain),
    };

    let packs = Section {
        title: env.t("form.packs").to_owned(),
        hint: env.t("form.packsHint").to_owned(),
        rows: vec![
            Field::new(
                "status",
                env.t("form.status"),
                Control::Status {
                    text: status_text,
                    tone: status_tone,
                },
            ),
            Field::new(
                "rescan",
                env.t("form.packs"),
                Control::Button {
                    label: env.t("form.rescan").to_owned(),
                },
            ),
        ],
    };

    form([appearance, packs]).on(Act::Form).into()
}

fn pet_gallery(state: &CenterPattern, config: &Config, env: &Env) -> Node {
    let narrow = env.frame().width > 0 && env.frame().width < NARROW_WIDTH;
    let body: Node = match &state.scan_state {
        ScanState::Idle | ScanState::Scanning => empty(env.t("pets.loading")).kind(EmptyKind::Loading).into(),
        ScanState::Failed(why) if state.pets.is_empty() => empty(env.t("pets.failedTitle"))
            .kind(EmptyKind::Failed)
            .hint(env.tf("pets.failedHint", &[("why", why)]))
            .action(button(env.t("form.rescan")).on(Act::Rescan))
            .into(),
        ScanState::Ready | ScanState::Failed(_) if state.pets.is_empty() => empty(env.t("pets.emptyTitle"))
            .hint(env.t("pets.emptyHint"))
            .action(button(env.t("form.rescan")).on(Act::Rescan))
            .into(),
        ScanState::Ready | ScanState::Failed(_) => {
            let selected = config.pattern == Pattern::Pet;
            let min_tile = if narrow { 110.0 } else { 140.0 };
            List::of(
                PETS_LIST,
                state.pets.iter().map(|pet| {
                    let is_current = selected && pet.id.eq_ignore_ascii_case(&config.pet);
                    let meta = env.tf(
                        "pets.meta",
                        &[("source", &source_label(pet.source, env)), ("rows", &pet.rows)],
                    );
                    let mut item = row_item(pet.id.as_str(), pet.display_name.as_str())
                        .lead(icon("paw-print").tone(if is_current { Tone::Accent } else { Tone::Dim }))
                        .meta(text(meta).dim().size(Size::S))
                        .on(Act::PickPet(pet.id.clone()));
                    if is_current {
                        item = item.trail(badge(env.t("pets.active")).tone(Tone::Accent));
                    }
                    item
                }),
            )
            .grid(Columns::Least(min_tile))
            .look(Look::Tile)
            .gap(Size::S)
            .into()
        }
    };
    column([body]).gap(Size::S).title(env.t("pets.gallery")).into()
}

pub fn manage(state: &CenterPattern, env: &Env) -> Node {
    let config = state.config(env);
    column([
        preview_card(state, &config, env),
        controls_form(state, &config, env),
        pet_gallery(state, &config, env),
    ])
    .gap(Size::M)
    .into()
}
