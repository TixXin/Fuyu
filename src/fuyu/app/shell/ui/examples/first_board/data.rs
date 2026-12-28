use app_kit::Lang;
use app_shell_core::board::layout::Layout;
use app_shell_ui::board::{
    Board,
    welcome::{Inventory, Stage, Step, Welcome},
};
use gpui::Context;

use crate::samples;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Case {
    HelloNew,
    HelloExisting,
    TourClosed,
    TourOpen,
    ChoosePicked,
    ChooseZero,
    ChooseNoneLeft,
    EmptyIdle,
    InventoryLoading,
    InventoryDisabled,
    InventoryBroken,
    StorageError,
    SafeMode,
    HostFailed,
    PendingInstalling,
    PendingOffline,
    PendingFailedDetails,
    PendingMissingDetails,
    PendingUnavailable,
    ChangesWithWidgets,
    PendingWithWidgets,
    PendingWithWidgetsSmall,
    PluginStep,
    PluginStepWithWidgets,
}

fn profiles(lang: Lang) -> Vec<String> {
    let pairs = [
        ("写代码", "Coding"),
        ("办公", "Office"),
        ("学习", "Study"),
        ("休闲", "Fun"),
    ];
    pairs
        .into_iter()
        .map(|(zh, en)| if lang == Lang::Zh { zh } else { en }.to_owned())
        .collect()
}

pub fn stress_names(lang: Lang) -> Vec<String> {
    match lang {
        Lang::Zh => vec![
            "雾岛计时".to_owned(),
            "雾岛计时".to_owned(),
            "Northbound Harbor Telemetry and Extended Diagnostics Companion Module".to_owned(),
            "极光港湾持续遥测诊断组件超长无空格标识名称演示版本四".to_owned(),
            "灯塔便签".to_owned(),
            "潮汐日历".to_owned(),
        ],
        Lang::En => vec![
            "MistClock".to_owned(),
            "MistClock".to_owned(),
            "Northbound Harbor Telemetry and Extended Diagnostics Companion Module".to_owned(),
            "AuroraHarborContinuousTelemetryDiagnosticsModuleWithoutAnyWordBreaksV4".to_owned(),
            "Lantern Notes".to_owned(),
            "Tide Calendar".to_owned(),
        ],
    }
}

fn choices(lang: Lang, mode: ChooseMode) -> Vec<(String, Option<bool>)> {
    let mut names = stress_names(lang);
    names.push(if lang == Lang::Zh { "港湾剪贴" } else { "Harbor Clips" }.to_owned());
    names.push(if lang == Lang::Zh { "海风译站" } else { "Breeze Translate" }.to_owned());
    match mode {
        ChooseMode::Picked => names
            .into_iter()
            .enumerate()
            .map(|(index, name)| {
                let state = match index {
                    0 | 2 | 4 => Some(true),
                    6 => None,
                    _ => Some(false),
                };
                (name, state)
            })
            .collect(),
        ChooseMode::Zero => names
            .into_iter()
            .enumerate()
            .map(|(index, name)| (name, if index == 6 { None } else { Some(false) }))
            .collect(),
        ChooseMode::NoneLeft => names.into_iter().map(|name| (name, None)).collect(),
    }
}

#[derive(Clone, Copy)]
enum ChooseMode {
    Picked,
    Zero,
    NoneLeft,
}

fn changes_notes(lang: Lang) -> Vec<String> {
    match lang {
        Lang::Zh => vec![
            "首页可直接挑选虚构组件，跳过后才会按默认清单补齐。".to_owned(),
            "断网后已记下未完成的 4 个示例模块，联网后会自动续装。".to_owned(),
            "极光港湾持续遥测诊断组件超长无空格标识名称演示版本四 已支持离线重试。".to_owned(),
        ],
        Lang::En => vec![
            "Pick fictional plugins right from Home; skipping queues the default bundle.".to_owned(),
            "Four pending sample modules stay queued offline and resume automatically.".to_owned(),
            "AuroraHarborContinuousTelemetryDiagnosticsModuleWithoutAnyWordBreaksV4 supports retry."
                .to_owned(),
        ],
    }
}

pub fn apply(case: Case, lang: Lang, fake: &samples::Fake, board: &mut Board, cx: &mut Context<Board>) {
    let names = stress_names(lang);
    let with_widgets = |board: &mut Board, cx: &mut Context<Board>| {
        board.set_kinds(fake.kinds(), cx);
        board.set_layout(samples::usual(), cx);
        board.inventory(Inventory::Active, true, cx);
    };
    let bare = |board: &mut Board, inventory: Inventory, chosen: bool, cx: &mut Context<Board>| {
        board.set_kinds(Vec::new(), cx);
        board.set_layout(Layout::default(), cx);
        board.inventory(inventory, chosen, cx);
    };
    let step = |left: usize| Step {
        key: "mail#setup".into(),
        title: if lang == Lang::Zh { "连接邮箱" } else { "Connect mail" }.into(),
        maker: if lang == Lang::Zh { "邮件" } else { "Mail" }.into(),
        left,
    };
    match case {
        Case::PluginStep => {
            bare(board, Inventory::Active, true, cx);
            board.welcome(Welcome::Idle, cx);
            board.set_step(Some(step(2)), cx);
        }
        Case::PluginStepWithWidgets => {
            with_widgets(board, cx);
            board.welcome(Welcome::Idle, cx);
            board.set_step(Some(step(1)), cx);
        }
        Case::HelloNew => {
            bare(board, Inventory::None, false, cx);
            board.welcome(Welcome::Hello, cx);
        }
        Case::HelloExisting => {
            bare(board, Inventory::Active, false, cx);
            board.welcome(Welcome::Hello, cx);
        }
        Case::TourClosed => {
            bare(board, Inventory::None, false, cx);
            board.welcome(Welcome::Tour { expanded: false }, cx);
        }
        Case::TourOpen => {
            bare(board, Inventory::None, false, cx);
            board.welcome(Welcome::Tour { expanded: true }, cx);
        }
        Case::ChoosePicked => {
            bare(board, Inventory::None, false, cx);
            board.welcome(
                Welcome::Choose {
                    profiles: profiles(lang),
                    choices: choices(lang, ChooseMode::Picked),
                },
                cx,
            );
        }
        Case::ChooseZero => {
            bare(board, Inventory::None, false, cx);
            board.welcome(
                Welcome::Choose {
                    profiles: profiles(lang),
                    choices: choices(lang, ChooseMode::Zero),
                },
                cx,
            );
        }
        Case::ChooseNoneLeft => {
            bare(board, Inventory::Active, false, cx);
            board.welcome(
                Welcome::Choose {
                    profiles: profiles(lang),
                    choices: choices(lang, ChooseMode::NoneLeft),
                },
                cx,
            );
        }
        Case::EmptyIdle => {
            bare(board, Inventory::None, false, cx);
            board.welcome(Welcome::Idle, cx);
        }
        Case::InventoryLoading => {
            bare(board, Inventory::Loading, false, cx);
            board.welcome(Welcome::Hello, cx);
        }
        Case::InventoryDisabled => {
            bare(board, Inventory::Disabled, false, cx);
            board.welcome(Welcome::Idle, cx);
        }
        Case::InventoryBroken => {
            bare(board, Inventory::Broken, false, cx);
            board.welcome(Welcome::Idle, cx);
        }
        Case::StorageError => {
            bare(board, Inventory::None, false, cx);
            board.welcome(Welcome::Storage, cx);
        }
        Case::SafeMode => {
            bare(board, Inventory::None, false, cx);
            board.welcome(Welcome::Safe, cx);
        }
        Case::HostFailed => {
            bare(board, Inventory::None, false, cx);
            board.welcome(Welcome::Failed, cx);
        }
        Case::PendingInstalling => {
            bare(board, Inventory::None, false, cx);
            board.welcome(
                Welcome::Pending {
                    stage: Stage::Installing,
                    names: names[..5].to_vec(),
                    total: 7,
                    details: false,
                },
                cx,
            );
        }
        Case::PendingOffline => {
            bare(board, Inventory::None, false, cx);
            board.welcome(
                Welcome::Pending {
                    stage: Stage::Offline,
                    names: names[..5].to_vec(),
                    total: 7,
                    details: false,
                },
                cx,
            );
        }
        Case::PendingFailedDetails => {
            bare(board, Inventory::None, false, cx);
            board.welcome(
                Welcome::Pending {
                    stage: Stage::Failed,
                    names,
                    total: 8,
                    details: true,
                },
                cx,
            );
        }
        Case::PendingMissingDetails => {
            bare(board, Inventory::None, false, cx);
            board.welcome(
                Welcome::Pending {
                    stage: Stage::Missing,
                    names: names[..5].to_vec(),
                    total: 6,
                    details: true,
                },
                cx,
            );
        }
        Case::PendingUnavailable => {
            bare(board, Inventory::None, false, cx);
            board.welcome(
                Welcome::Pending {
                    stage: Stage::Unavailable,
                    names: names[..4].to_vec(),
                    total: 5,
                    details: false,
                },
                cx,
            );
        }
        Case::ChangesWithWidgets => {
            with_widgets(board, cx);
            board.welcome(Welcome::Changes(changes_notes(lang)), cx);
        }
        Case::PendingWithWidgets => {
            with_widgets(board, cx);
            board.welcome(
                Welcome::Pending {
                    stage: Stage::Offline,
                    names: names[..5].to_vec(),
                    total: 7,
                    details: false,
                },
                cx,
            );
        }
        Case::PendingWithWidgetsSmall => {
            with_widgets(board, cx);
            board.welcome(
                Welcome::Pending {
                    stage: Stage::Offline,
                    names: names[..4].to_vec(),
                    total: 6,
                    details: false,
                },
                cx,
            );
        }
    }
}
