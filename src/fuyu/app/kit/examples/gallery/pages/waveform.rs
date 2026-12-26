use app_kit::{Live, Size, Tone, stack::Stack, waveform::{WaveStyle, Waveform}};
use gpui::{App, AppContext, ParentElement, Window};

use super::{State, say, state};

fn levels(count: usize) -> impl Iterator<Item = f32> {
    (0..count).map(|at| {
        let turn = at as f32;
        (0.45 + 0.35 * (turn * 0.21).sin() + 0.2 * (turn * 1.3).cos()) * (0.35 + 0.65 * (turn * 0.043).sin().abs())
    })
}

pub fn states(_: &mut Window, cx: &mut App) -> Vec<State> {
    let (loud, quiet) = (cx.new(|_| Live::number(0.4)), cx.new(|_| Live::number(0.0)));
    let (bars, rows, waves, rest) = (loud.clone(), loud.clone(), loud, quiet);
    vec![
        state("bars", move |_, cx| {
            let name = say(cx, "正在播放", "Now playing");
            Stack::new("s").across().gap(Size::Xl).children([(4, 12.0), (5, 16.0), (7, 28.0)].into_iter().enumerate().map(|(at, (count, tall))| Waveform::live(("w", at), name.clone(), bars.clone()).style(WaveStyle::Bars(count)).height(tall))).child(Waveform::live("good", name.clone(), bars.clone()).paint(Tone::Good))
        }),
        state("bars across, voice", move |_, cx| {
            let name = say(cx, "正在听", "Listening");
            Stack::new("s").child(Waveform::live("a", name.clone(), rows.clone()).style(WaveStyle::Bars(0))).child(Waveform::live("b", name, rows.clone()).style(WaveStyle::Trace).paint(Tone::Danger))
        }),
        state("wave", move |_, cx| Waveform::live("w", say(cx, "正在播放", "Now playing"), waves.clone()).style(WaveStyle::Wave)),
        state("no sound", move |_, cx| {
            let name = say(cx, "正在播放", "Now playing");
            Stack::new("s").child(Waveform::live("a", name.clone(), rest.clone())).child(Waveform::live("b", name.clone(), rest.clone()).style(WaveStyle::Trace)).child(Waveform::live("c", name, rest.clone()).style(WaveStyle::Wave))
        }),
        state("given levels", |_, cx| {
            let name = say(cx, "语音消息", "Voice message");
            Stack::new("s").child(Waveform::levels("a", name.clone(), levels(160))).child(Waveform::levels("b", name, levels(9)).style(WaveStyle::Bars(9)).paint(Tone::Plain))
        }),
    ]
}
