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
    BrandTitle: "浮屿 Fuyu", "Fuyu";
    Slogan: "一座留白的小岛，由你定义它的模样。", "A little island. Yours to shape.";
    Colophon: "感谢每一位参与建设这座小岛的人。", "Thank you to everyone helping shape this little island.";
    CopyEnv: "复制环境信息", "Copy diagnostics";
    CopiedEnv: "已复制", "Copied";
    ChannelStable: "正式版", "Stable";
    ChannelBeta: "测试版", "Beta";
    ChannelDev: "开发版", "Dev";
    FixedSub: "开发版或便携免安装副本不会自动检查更新，你仍可查看更新记录与偏好设置", "Dev or standalone copies do not self-update. You can still view release notes and preferences";
    ViewNotes: "查看更新内容", "View release notes";
    ViewReleases: "查看更新记录", "Release notes";
    Skip: "跳过此版本", "Skip version";
    Unskip: "取消跳过", "Unskip";
    SkippedHint: "已跳过 {}，仍可在此随时安装", "Skipped {}; you can still install it below";
    Snooze: "稍后提醒", "Remind later";
    BackupNote: "更新前自动备份本地设置与数据", "Auto-backup before updating";
    OpenBackup: "备份与恢复 →", "Open Backups →";
    OpenTrouble: "故障排查", "Troubleshooting";
    SecPreferences: "更新偏好", "Update preferences";
    SecLinks: "项目与资源", "Project & Links";
    SecCommunity: "社区与致谢", "Community & Credits";
    PrefChannel: "版本通道", "Release channel";
    PrefChannelHelp: "测试版更早拿到新功能，也更容易出问题；切回正式版不会降级", "Beta gets new features earlier; switching back to Stable never downgrades";
    PrefReminder: "新版本提示方式", "Update reminders";
    PrefReminderHelp: "决定新版本准备好后是否在岛上弹出一次性横幅", "Choose whether ready updates show a one-time island banner";
    ReminderFull: "完整提示", "Full";
    ReminderQuiet: "仅静默微章", "Quiet";
    ReminderManual: "仅手动", "Manual";
    PrefBackup: "更新前自动备份", "Backup before updating";
    PrefBackupHelp: "已开启 · 设置、插件和数据会在安装前自动留存一份本地快照", "On · Settings, plugins and data are snapshotted locally before every update";
    LinkHistory: "更新记录", "Release notes";
    LinkHistorySub: "查看本版与过往版本变化", "See what changed across versions";
    LinkSite: "官方网站", "Website";
    LinkSiteSub: "fuyu.tix.xin · 文档与插件市场", "fuyu.tix.xin · Docs & Plugin Market";
    LinkReport: "问题反馈", "Report an issue";
    LinkReportSub: "提交 Bug 或功能建议", "File bugs or feature ideas";
    LinkSource: "开源仓库", "Source code";
    LinkSourceSub: "github.com/TixXin/fuyu", "github.com/TixXin/fuyu";
    CommunityGroup: "交流群", "Community Groups";
    CommunityGroupSub: "加入浮屿微信群或 QQ 群，获取测试版尝鲜与问题答疑。", "Join the Fuyu WeChat or QQ groups for beta previews and Q&A.";
    CommunityQr: "查看二维码", "Show QR";
    CommunityContrib: "贡献者", "Contributors";
    CommunityAll: "全部名单", "View all";
    CommunityPeers: "等共创者与测试伙伴", "& contributors and testers";
    LinkLicense: "开源许可", "License";
    LinkThirdParty: "第三方声明", "Third-party notices";
    LinkPrivacy: "隐私政策", "Privacy";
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
    NotChecked: "没查到更新", "Updates could not be checked";
    NotDownloaded: "新版本没下好", "The new version was not downloaded";
    NotStarted: "没能开始更新", "The update could not start";
    ReasonOffline: "现在没有联网，连上后再试。", "You are offline. Try again once you are connected.";
    ReasonMissing: "更新服务器上暂时找不到这一项，请稍后再试。", "The update server does not have it right now. Try again later.";
    ReasonAnswer: "更新服务器没有正常回应（{}），请稍后再试。", "The update server did not answer properly ({}). Try again later.";
}
