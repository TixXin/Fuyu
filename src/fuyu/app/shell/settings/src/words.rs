use app_kit::Lang;
use gpui::SharedString;

#[macro_use]
mod layout;
#[macro_use]
mod status;

macro_rules! words {
    ($($name:ident: $zh:literal, $en:literal;)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Word { $($name),* }
        impl Word {
            pub const ALL: &'static [Self] = &[$(Self::$name),*];
            pub const fn text(self, lang: Lang) -> &'static str {
                match (self, lang) {
                    $((Self::$name, Lang::Zh) => $zh, (Self::$name, Lang::En) => $en,)*
                }
            }
            pub fn shared(self, lang: Lang) -> SharedString { self.text(lang).into() }
        }
    };
}

macro_rules! with_place_words {
    ($($before:tt)*) => {
        with_status_words! {
            $($before)*
            SearchResults: "设置搜索结果", "Settings search results";
            MarketReadOnly: "仅可查看", "Read only";
            MarketNoOffer: "缺安装包", "No package";
            MarketDuplicate: "编号重复", "Duplicate ID";
            MarketRemoved: "已撤下", "Withdrawn";
            MarketBlocked: "已阻止", "Blocked";
            MarketUnavailable: "暂不可用", "Unavailable";
            MarketUnsupported: "不支持", "Unsupported";
            MarketMismatch: "安装信息不符", "Install mismatch";
            DetailCurrent: "已安装", "Installed";
            DetailUpdate: "可更新至", "Update to";
            DetailListing: "市场版本", "Market version";
            DetailPublisher: "发布者 {}", "by {}";
            DetailUnknown: "发布者未知", "Publisher unknown";
            DetailRefresh: "无法核对安装包，请刷新市场后再试。", "Package unavailable. Refresh the market and try again.";
            DetailMismatch: "市场记录与已装版本不符，请刷新后再试。", "The installed version differs from the market record. Refresh and try again.";
            DetailRuntimeChanged: "运行方式有变，暂不能更新。请刷新后核对。", "Runtime changed. Update blocked. Refresh to review.";
            DetailDuplicate: "同一编号有多条记录，请刷新后再试。", "More than one entry has this ID. Refresh and try again.";
            DetailUses: "市场版本会用到的能力", "What the market version can access";
            MarketRefresh: "包或来源已更新，请核对后再操作。", "The package or its source changed. Review the listing before trying again.";
            MarketNoReader: "只能查看市场，暂时不能安装或更新。", "The market is read only. Installation and updates are unavailable.";
            MarketMissing: "这个包已不在市场，请查看最新列表。", "This package is no longer available. Check the latest listing.";
            MarketConflict: "市场里有重复编号，请等发布者修正后再试。", "Two listings share an ID. Try again after the publisher fixes it.";
            MarketBusy: "插件正忙，请稍后再试。", "This plugin is busy. Try again later.";
            MarketWrite: "写入失败，请检查磁盘空间和写入权限。", "Write failed. Check disk space and permissions.";
            MarketOffline: "市场暂不可用，请稍后再试。", "The market is unavailable. Try again later.";
            MarketRepo: "仓库已变", "New repository";
            MarketSigner: "签名人已变", "New signer";
            MarketAskRepo: "换仓库？", "New repo?";
            MarketAskSigner: "换签名人？", "New signer?";
            MarketReview: "请核对新来源，确认后再操作。", "Review the new source and confirm before continuing.";
            MarketAgree: "确认使用新来源", "Confirm new source";
            MarketRow: "条目", "Listing";
            GestureUnknownAction: "未知动作", "Unknown action";
            GestureUnsetFailed: "没能恢复到未设置，请重试", "Could not unset this gesture. Try again.";
            GestureUndoConflict: "设置变了。现在是「{now}」，原来是「{want}」。已保留当前设置", "The setting changed. Current action is '{now}'. Previous action was '{want}'. Kept the current setting.";
            DetailKeySource: "无法确认快捷键来自哪个插件", "Can't verify the source of this shortcut";
            DetailKeyRepeated: "插件或命令编号重复，暂时不能改", "Duplicate plugin or command ID. Editing is disabled";
            PluginSourceChanged: "这页对应的安装已变。请重新读取后再改", "This installation has changed. Reload before editing";
            PluginSourceUnknown: "无法核实原安装。请重新读取后再改", "Can't verify the original installation. Reload before editing";
            PluginChoicesOffline: "暂时无法获取选项，请稍后重新读取", "Choices are unavailable. Reload later";
            PluginChoicesDemo: "演示时无法刷新选项", "Refreshing choices is unavailable in this demo";
            PluginChoicesStopped: "插件未运行，暂时无法刷新", "The plugin isn't running. Refresh is unavailable";
            PlaceBarRepeated: "收起组件的排列有重复，暂时不能改", "Duplicate items in the closed island layout";
            PlaceBarUnknown: "读不到收起组件的排列", "Can't read the closed island layout";
            PlaceBarOffer: "插件重复声明了这个收起组件", "The plugin lists this item more than once";
            PlaceBarSource: "无法确认收起组件的来源", "Can't verify the source of this item";
            PlaceBarChanged: "排列或组件已变，请重新核对", "The layout or item changed. Check it again";
            PlaceBarCheck: "无法确认结果，请核对现在的排列", "Couldn't confirm the change. Check the current layout";
            PlaceBarFailed: "请核对收起组件的排列后再试", "Check the closed island layout and try again";
            PlaceBarPrevious: "上次更改", "Previous change";
            BarReviewTitle: "收起时的组件", "Closed island items";
            BarReviewOnly: "仅查看", "View only";
            BarRepeatSaved: "排列中有重复组件", "Duplicate saved items";
            BarRepeatOffer: "插件重复提供了组件", "Duplicate plugin items";
            BarIncomplete: "部分组件暂缺", "Some items are unavailable";
            BarExtraData: "排列中有无法还原的数据", "Some layout data can't be restored";
            BarReviewAtHome: "点组件行前往首页", "Select the row to go to Home";
            BarResetOne: "还原 1 个组件的位置、显隐和「更多」设置", "Reset placement, visibility and More for 1 item";
            BarResetScope: "还原 {} 个组件的位置、显隐和「更多」设置", "Reset placement, visibility and More for all {} items";
            BarResetAsk: "确认还原排列", "Reset layout";
            BarResetBack: "已撤销排列还原", "Previous layout restored";
            BarResetDone: "排列已还原为自动", "Layout reset to automatic";
            BarResetMiss: "排列未保存，请重新核对", "Layout not saved. Check again.";
            BarResetExpired: "排列或来源已变，未撤销", "Layout or source changed. Undo skipped.";
            TableUndoLost: "旧行或旧列无法还原，不能撤销", "Can't undo. Old rows or columns can't be restored";
            TableUndoChanged: "表格或插件已变，不能撤销", "Can't undo. The table or plugin changed";
            UninstallKeepAsk: "卸载并保留数据？", "Uninstall and keep data?";
            UninstallDeleteAsk: "卸载并删除数据？", "Uninstall and delete data?";
            UninstallLoss: "删除数据也会删除已存密码，两者都无法恢复。", "Deleting data also removes saved passwords. Neither can be recovered.";
            ConfirmKeepData: "确认卸载并保留数据", "Confirm uninstall and keep data";
            ConfirmDeleteData: "确认卸载并删除数据", "Confirm uninstall and delete data";
            UninstallChanged: "插件状态已变，请核对后再试。", "The plugin status changed. Check it and try again.";
            UninstallBusy: "插件正忙，请稍后再试。", "The plugin is busy. Try again later.";
            UninstallUnknown: "无法确认卸载结果，请核对插件列表。", "Couldn't confirm the removal. Check the plugin list.";
            LookClearOverride: "清除手动值，跟随默认设置", "Clear the manual value and follow the default";
            LookAlreadyDefault: "已跟随默认设置，无需还原", "Already using the default";
            LookAlreadyBack: "已是原值，无需撤销", "Already at the previous value";
            LookReviewRow: "请到外观页核对", "Check in Appearance";
            LookLocked: "受限", "Locked";
            LookSolidFirst: "纯色下不能改，请先换材质", "Switch from Solid to edit this";
            LookResetAfter: "写入后又有变化，请核对", "Changed after saving. Check again";
            LookResetUnread: "写入后读不到，请核对", "Couldn't read back. Check again";
            RestoreSet: "恢复 {} 项默认值", "Restore {} items";
            RestoreSetOne: "恢复 1 项默认值", "Restore 1 item";
            RestoreSetAsk: "确认恢复 {} 项？", "Restore {} items?";
            RestoreSetAskOne: "确认恢复 1 项？", "Restore 1 item?";
            RestoreSetConfirm: "确认恢复 {} 项默认值", "Confirm restoring {} items to defaults";
            RestoreSetConfirmOne: "确认恢复 1 项默认值", "Confirm restoring 1 item to its default";
            RestoreSetSkip: "跳过的项目不受影响", "Skipped items stay unchanged";
            RestoreSetReview: "清单已变，请重新确认", "List changed. Confirm again.";
            RestoreResults: "插件恢复明细", "Plugin restore details";
            RestoreAvailable: "可撤销", "Can undo";
            RestoreExpired: "已过期", "Expired";
            RestoreUnconfirmed: "未确认", "Unconfirmed";
            RestoreMissed: "已跳过", "Skipped";
            RestoreMissing: "原插件或设置项已不在列表中", "The original plugin or setting is no longer listed.";
            RestoreUnmatched: "无法确认还是原来的插件和设置项", "Could not verify the original plugin and setting.";
            RestoreLocate: "查看设置项", "Show setting";
            SizeSlot: "第 {} 档", "Slot {}";
            SizeCopy: "重复", "Duplicate";
        }
    };
}

with_layout_words!(with_place_words);

impl Word {
    pub(crate) fn choices_changed(lang: Lang) -> SharedString {
        match lang {
            Lang::Zh => "选项已变，未移除。请重新选择",
            Lang::En => "Choices changed. Nothing removed. Choose again.",
        }.into()
    }

    pub(crate) fn saving_previous_choices(lang: Lang) -> SharedString {
        match lang {
            Lang::Zh => "正按原名单保存，新选项尚未提交",
            Lang::En => "Saving with the earlier choices. The new list applies next time.",
        }.into()
    }

    pub(crate) const fn notice_cancelled(lang: Lang) -> &'static str {
        match lang {
            Lang::Zh => "已取消确认",
            Lang::En => "Confirmation cancelled",
        }
    }

    pub fn runtime(runtime: fuyu_api::PluginRuntime) -> Self {
        match runtime {
            fuyu_api::PluginRuntime::Rust => Self::RustPlugin,
            fuyu_api::PluginRuntime::Node => Self::NodePlugin,
        }
    }

    pub const fn runtime_brief(runtime: fuyu_api::PluginRuntime) -> &'static str {
        match runtime {
            fuyu_api::PluginRuntime::Rust => "Rust",
            fuyu_api::PluginRuntime::Node => "Node",
        }
    }
}
