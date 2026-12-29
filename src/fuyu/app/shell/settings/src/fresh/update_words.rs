use app_kit::Lang;
use gpui::SharedString;

macro_rules! update_words {
    ($($name:ident: $zh:literal, $en:literal;)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum UpdateWord { $($name),* }

        impl UpdateWord {
            pub const fn text(self, lang: Lang) -> &'static str {
                match (self, lang) {
                    $((Self::$name, Lang::Zh) => $zh, (Self::$name, Lang::En) => $en,)*
                }
            }

            pub fn shared(self, lang: Lang) -> SharedString {
                self.text(lang).into()
            }
        }
    };
}

update_words! {
    Slogan: "一座留白的小岛，由你定义它的模样。", "A little island. Yours to shape.";
    Colophon: "感谢每一位参与建设这座小岛的人。", "Thank you to everyone helping shape this little island.";
    CopyEnv: "复制环境信息", "Copy diagnostics";
    ChannelStable: "正式版", "Stable";
    ChannelBeta: "测试版", "Beta";
    ViewNotes: "查看更新内容", "View release notes";
    Skip: "跳过此版本", "Skip version";
    Unskip: "取消跳过", "Unskip";
    SkippedHint: "已跳过 {}，仍可在此随时安装", "Skipped {}; you can still install it below";
    Snooze: "稍后提醒", "Remind later";
    BackupNote: "更新前自动备份本地设置与数据", "Auto-backup before updating";
    OpenBackup: "备份与恢复", "Backups";
    OpenTrouble: "故障排查", "Troubleshooting";
    DialogReady: "浮屿已准备好更新", "Fuyu is ready to update";
    DialogDownloading: "正在下载浮屿 {}", "Downloading Fuyu {}";
    DialogPortable: "发现新版本 {}", "New version {} available";
    DialogLatest: "浮屿更新说明", "Fuyu release notes";
    DialogFailed: "上次没能更新到 {}", "Update to {} did not complete";
    DialogRollback: "已安全恢复到原版本并保留全部数据。", "Safely rolled back to the previous version with your data intact.";
    DialogPortableHint: "便携版不自动覆盖安装。前往下载页面获取压缩包，解压覆盖到当前目录即可。", "Portable builds do not self-install. Download the archive and extract it over this folder.";
    DialogNoNotes: "这个版本没有附带详细更新说明，可以前往 GitHub 发布页查看。", "No detailed changelog was included. Check GitHub Releases for full notes.";
    CatAll: "全部", "All";
    CatAdded: "新功能", "New";
    CatImproved: "改进", "Improved";
    CatFixed: "修复", "Fixed";
    TitlesOnly: "仅看标题", "Titles only";
    ExpandAll: "展开全部详情", "Expand details";
    KnownIssues: "已知问题", "Known issues";
    AllReleases: "全部历史版本", "All releases";
    Recheck: "重新检查更新", "Check again";
    Done: "知道了", "Got it";
}
