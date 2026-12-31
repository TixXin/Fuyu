use fuyu_plugin::{
    Env, Node,
    view::{Clock, Size, Tone, badge, button, column, row, text, time_text},
};

use crate::model::{Config, Mode, RecentCall, VerdictTag};
use crate::sessions::first_line;
use crate::{Act, Antigravity};

const SUMMARY_CHARS: usize = 80;

fn mode_badge(env: &Env, mode: Mode) -> Node {
    let (key, tone) = match mode {
        Mode::Turbo => ("mode.turbo", Tone::Dim),
        Mode::Triage => ("mode.triage", Tone::Accent),
        Mode::Strict => ("mode.strict", Tone::Warn),
    };
    badge(env.t(key)).tone(tone).into()
}

fn verdict_tone(verdict: VerdictTag) -> Tone {
    match verdict {
        VerdictTag::Allow | VerdictTag::Low => Tone::Good,
        VerdictTag::Deny | VerdictTag::Unanswered => Tone::Danger,
        VerdictTag::Ask | VerdictTag::NoAi => Tone::Warn,
        VerdictTag::Skipped => Tone::Dim,
    }
}

fn recent_item(env: &Env, item: &RecentCall) -> Node {
    let tag = badge(env.t(item.verdict.text_key())).tone(verdict_tone(item.verdict));
    let cmd = text(first_line(&item.command, SUMMARY_CHARS)).size(Size::S).grow();
    let when = time_text(Clock::Ago(item.at_ms)).size(Size::S).tone(Tone::Dim);
    row([Node::from(tag), cmd.into(), when.into()])
        .gap(Size::S)
        .wrap()
        .into()
}

fn recent_view(app: &Antigravity, env: &Env) -> Node {
    let mut head: Vec<Node> = vec![text(env.t("recent.title")).bold().grow().into()];
    if !app.recent.is_empty() {
        head.push(
            button(env.t("recent.clear"))
                .ghost()
                .on(Act::ClearRecent)
                .into(),
        );
    }
    let mut lines: Vec<Node> = vec![row(head).gap(Size::S).wrap().into()];
    if app.recent.is_empty() {
        lines.push(text(env.t("recent.empty")).dim().size(Size::S).into());
    } else {
        lines.extend(app.recent.iter().map(|item| recent_item(env, item)));
    }
    column(lines).gap(Size::Xs).card().into()
}

fn state_view(app: &Antigravity, cfg: &Config, env: &Env) -> Node {
    let mut lines: Vec<Node> = vec![mode_badge(env, cfg.mode)];
    if app.settings_lost || cfg.mode_invalid {
        lines.push(text(env.t("mode.lost")).tone(Tone::Danger).into());
    }
    if cfg.mode == Mode::Triage {
        let (ai_key, ai_tone) = if !app.ai_info.ready {
            ("mode.aiMissing", Tone::Warn)
        } else if app.ai_info.local {
            ("mode.aiLocal", Tone::Dim)
        } else if !cfg.allow_cloud_ai {
            ("mode.aiCloudOff", Tone::Warn)
        } else {
            ("mode.aiCloudOn", Tone::Dim)
        };
        lines.push(text(env.t(ai_key)).tone(ai_tone).size(Size::S).into());
    }
    if cfg.prefixes_clipped {
        let kept = cfg.allow_prefixes.len();
        lines.push(
            text(env.tf("mode.prefixClipped", &[("kept", &kept)]))
                .tone(Tone::Warn)
                .size(Size::S)
                .into(),
        );
    }

    column(lines).gap(Size::Xs).into()
}

pub fn page(app: &Antigravity, cfg: &Config, env: &Env) -> Node {
    column([state_view(app, cfg, env), recent_view(app, env)]).gap(Size::M).into()
}
