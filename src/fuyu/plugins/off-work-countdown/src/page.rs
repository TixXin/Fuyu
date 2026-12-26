use fuyu_plugin::view::{Align, Amount, Button, Clock, EmptyKind, Figure, Metric, Node, Size, Tone, badge, button, column, empty, metric, progress, row, text};
use fuyu_plugin::Env;

use crate::model::{OffWorkSettings, RestMode, ShiftProblem};
use crate::schedule::{DAY_MS, OffWorkEvaluation, OffWorkPhase, evaluate_off_work, clock_text, duration_parts, format_money};
use crate::{Act, OffWork};

const NARROW_WIDTH: u32 = 380;

pub fn phase_title(eval: &OffWorkEvaluation, env: &Env) -> String {
    match eval.phase {
        OffWorkPhase::ToLunch => env.t("phase.toLunch").to_owned(),
        OffWorkPhase::ToOffWork => {
            if eval.in_lunch { env.t("phase.inLunch").to_owned() } else { env.t("phase.toOffWork").to_owned() }
        }
        OffWorkPhase::AfterWork => {
            if eval.before_work { env.t("phase.beforeWork").to_owned() } else { env.t("phase.afterWork").to_owned() }
        }
        OffWorkPhase::RestDay => match &eval.holiday_name {
            Some(name) if !name.is_empty() => env.tf("phase.holidayRest", &[("name", name)]),
            _ => env.t("phase.weekendRest").to_owned(),
        },
    }
}

pub fn bar_prefix<'a>(eval: &OffWorkEvaluation, env: &'a Env) -> &'a str {
    match eval.phase {
        OffWorkPhase::ToLunch => env.t("bar.lunch"),
        OffWorkPhase::ToOffWork => env.t("bar.off"),
        OffWorkPhase::AfterWork => {
            if eval.before_work { env.t("bar.start") } else { env.t("bar.next") }
        }
        OffWorkPhase::RestDay => env.t("bar.rest"),
    }
}

pub fn render_page(plugin: &OffWork, env: &Env) -> Node {
    let settings = OffWorkSettings::read(env);
    let now_ms = env.now_ms() as i64;
    let offset = plugin.offset_minutes(env);
    let eval = match evaluate_off_work(now_ms, offset, &settings, &plugin.holidays) {
        Ok(eval) => eval,
        Err(problem) => return render_invalid(problem, env),
    };

    let mut page = column(Vec::<Node>::new()).gap(Size::S).padded();

    if eval.target_utc_ms.is_none() {
        let notice = empty(env.t("page.noWorkdayTitle"))
            .hint(env.t("page.noWorkdayHint"))
            .icon("calendar-off")
            .action(button(env.t("page.settings")).icon("settings").on(Act::OpenSettings));
        page = page.push(notice);
    } else {
        page = page.push(render_hero(&eval, &settings, env));
    }

    if let Some(cards) = render_cards(&eval, &settings, env) {
        page = page.push(cards);
    }

    if settings.use_holidays {
        page = page.push(render_holiday_footer(plugin, env));
    }

    if let Some(err) = &plugin.settings_error {
        page = page.push(text(env.tf("error.settingsFailed", &[("why", err)])).tone(Tone::Danger).size(Size::S));
    }

    page.into()
}

fn render_invalid(problem: ShiftProblem, env: &Env) -> Node {
    let hint = match problem {
        ShiftProblem::SameStartEnd => env.t("error.sameStartEnd"),
        ShiftProblem::InvalidClock => env.t("error.invalidClock"),
    };
    let card = empty(env.t("error.invalidShiftTitle"))
        .kind(EmptyKind::Failed)
        .hint(hint)
        .action(button(env.t("page.settings")).icon("settings").primary().on(Act::OpenSettings));
    column([Node::from(card)]).padded().into()
}

pub fn format_hero_clock(ms: u64, show_seconds: bool, env: &Env) -> String {
    let days = duration_parts(ms).0;
    let clock = clock_text(ms, show_seconds);
    if days > 0 { env.tf("span.daysClock", &[("days", &days), ("clock", &clock)]) } else { clock }
}

pub fn format_bar_clock(ms: u64, show_seconds: bool, env: &Env) -> String {
    let (days, hours, _, _) = duration_parts(ms);
    match (days, hours) {
        (0, _) => clock_text(ms, show_seconds),
        (_, 0) => env.tf("span.days", &[("days", &days)]),
        _ => env.tf("span.daysHours", &[("days", &days), ("hours", &hours)]),
    }
}

fn render_hero(eval: &OffWorkEvaluation, settings: &OffWorkSettings, env: &Env) -> Node {
    let title = phase_title(eval, env);
    let mut head_left = row([Node::from(text(title).bold().size(Size::M))]).gap(Size::Xs).align(Align::Center).wrap();

    if let Some(name) = &eval.makeup_workday_name {
        let label = if name.is_empty() { env.t("page.makeup").to_owned() } else { env.tf("page.makeupNamed", &[("name", name)]) };
        head_left = head_left.push(badge(label).tone(Tone::Warn));
    } else if settings.rest_mode == RestMode::Alternate {
        let label = if eval.is_big_week { env.t("page.bigWeek") } else { env.t("page.smallWeek") };
        head_left = head_left.push(badge(label).tone(Tone::Info));
    }
    if eval.overnight {
        head_left = head_left.push(badge(env.t("page.overnight")).tone(Tone::Dim));
    }

    let settings_btn = Button::icon_only("settings", env.t("page.settings")).on(Act::OpenSettings);
    let head = row([Node::from(head_left.grow()), settings_btn.into()]).align(Align::Between).gap(Size::Xs);

    let use_live_clock = settings.show_seconds && eval.remaining_ms < DAY_MS as u64 && eval.target_utc_ms.is_some();
    let main_figure = if use_live_clock {
        let target = u64::try_from(eval.target_utc_ms.unwrap_or(0).max(0)).unwrap_or(0);
        Metric::of(Figure::Time(Clock::Countdown(target))).size(Size::Xl)
    } else {
        metric(format_hero_clock(eval.remaining_ms, settings.show_seconds, env)).size(Size::Xl)
    };

    let mut hero = column([Node::from(head), main_figure.into()]).card().gap(Size::S);

    if eval.phase == OffWorkPhase::ToLunch
        && let Some(off_rem) = eval.off_work_remaining_ms
    {
        let sub = format_hero_clock(off_rem, false, env);
        hero = hero.push(text(env.tf("page.offWorkSub", &[("clock", &sub)])).dim().size(Size::S));
    }

    if eval.today_workday && eval.phase != OffWorkPhase::RestDay {
        let pct = (eval.work_progress * 100.0).round() as u32;
        let tone = if eval.in_lunch { Tone::Info } else { Tone::Accent };
        let bar = progress(env.t("page.progress"), Amount::Value(eval.work_progress)).tone(tone).size(Size::S);
        let pct_text = text(format!("{pct}%")).dim().size(Size::S).lines(1);
        hero = hero.push(row([Node::from(column([bar]).grow()), pct_text.into()]).gap(Size::S).align(Align::Center));
    }

    hero.into()
}

fn render_cards(eval: &OffWorkEvaluation, settings: &OffWorkSettings, env: &Env) -> Option<Node> {
    let mut cards: Vec<Node> = Vec::new();
    if let Some(payday) = &eval.payday {
        let label = text(env.t("payday.label")).dim().size(Size::S);
        let headline = if payday.is_today {
            env.t("payday.today").to_owned()
        } else if payday.days_left == 1 {
            env.t("payday.inOneDay").to_owned()
        } else {
            env.tf("payday.inDays", &[("days", &payday.days_left)])
        };
        let mut value = metric(headline).size(Size::L);
        if payday.is_today {
            value.tone = Tone::Accent;
        }
        let sub_text = if payday.adjusted {
            format!("{} · {}", payday.date, env.t("payday.adjusted"))
        } else {
            payday.date.clone()
        };
        let card = column([Node::from(label), value.into(), text(sub_text).dim().size(Size::Xs).into()])
            .card()
            .gap(Size::Xs)
            .grow();
        cards.push(card.into());
    }

    if let Some(earnings) = &eval.earnings {
        let sym = settings.currency_symbol.as_str();
        let label = text(env.t("earnings.label")).dim().size(Size::S);
        let mut value = metric(format_money(earnings.earned, sym)).size(Size::L);
        value.tone = Tone::Accent;
        let daily_str = format_money(earnings.daily_rate, sym);
        let sub = env.tf("earnings.daily", &[("daily", &daily_str), ("days", &earnings.workdays_in_month)]);
        let card = column([Node::from(label), value.into(), text(sub).dim().size(Size::Xs).into()])
            .card()
            .gap(Size::Xs)
            .grow();
        cards.push(card.into());
    }

    if cards.is_empty() {
        return None;
    }

    let narrow = env.frame().width > 0 && env.frame().width < NARROW_WIDTH;
    if narrow || cards.len() == 1 {
        Some(column(cards).gap(Size::S).into())
    } else {
        let mut container = row(cards).gap(Size::S);
        container.narrow = NARROW_WIDTH;
        Some(container.into())
    }
}

fn render_holiday_footer(plugin: &OffWork, env: &Env) -> Node {
    let (note, tone) = holiday_status_text(plugin, env);
    let label = if plugin.holiday_loading { env.t("holidays.loading") } else { env.t("holidays.refresh") };
    let mut refresh = button(label).icon("refresh-cw").busy(plugin.holiday_loading).on(Act::RefreshHolidays);
    refresh.size = Size::S;
    row([Node::from(text(note).tone(tone).size(Size::Xs).grow()), refresh.into()])
        .align(Align::Between)
        .gap(Size::Xs)
        .wrap()
        .into()
}

pub fn holiday_status_text(plugin: &OffWork, env: &Env) -> (String, Tone) {
    if plugin.holiday_loading {
        return (env.t("holidays.loading").to_owned(), Tone::Dim);
    }
    if let Some(err) = &plugin.holiday_error {
        return (env.tf("holidays.error", &[("why", err)]), Tone::Warn);
    }
    if plugin.holiday_unavailable {
        return (env.t("holidays.unavailable").to_owned(), Tone::Dim);
    }
    if !plugin.holiday_years.is_empty() {
        let years = join_years(&plugin.holiday_years);
        let mut msg = env.tf("holidays.ready", &[("years", &years)]);
        if !plugin.unknown_years.is_empty() {
            let missing = join_years(&plugin.unknown_years);
            msg.push_str(&env.tf("holidays.unknownYears", &[("years", &missing)]));
        }
        return (msg, Tone::Dim);
    }
    (env.t("holidays.idle").to_owned(), Tone::Dim)
}

fn join_years(years: &[i32]) -> String {
    years.iter().map(i32::to_string).collect::<Vec<_>>().join(" / ")
}
