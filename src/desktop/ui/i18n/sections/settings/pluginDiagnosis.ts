import type { DiagnosisCode, DiagnosisLevel } from "@fuyu/plugin-base/diagnosis";

export type PluginDiagnosisCodeText = { message: string; fix: string };

export type SettingsPluginDiagnosisText = {
  problems: string;
  uses: string;
  usedBy: string;
  ok: string;
  loading: string;
  offline: string;
  failed: string;
  usesNothing: string;
  usedByNobody: string;
  optional: string;
  fromApp: string;
  nobody: string;
  requires: (range: string) => string;
  enhances: (range: string) => string;
  through: (service: string) => string;
  open: (title: string) => string;
  fixLine: (fix: string) => string;
  marketHas: string;
  marketNone: string;
  viewInMarket: string;
  cliHint: string;
  levels: Record<DiagnosisLevel, string>;
  codes: Record<DiagnosisCode, PluginDiagnosisCodeText>;
};

export const zhCN: SettingsPluginDiagnosisText = {
  problems: "为什么",
  uses: "它依赖",
  usedBy: "依赖它的",
  ok: "没有发现问题，插件可以正常运行。",
  loading: "正在诊断…",
  offline: "插件进程没连上，现在看不到诊断。",
  failed: "这次没取到诊断，稍后会再试。",
  usesNothing: "不依赖别的服务或插件。",
  usedByNobody: "没有插件依赖它。",
  optional: "可选",
  fromApp: "浮屿",
  nobody: "没有提供方",
  requires: (range) => `要求 ${range}`,
  enhances: (range) => `可增强 ${range}`,
  through: (service) => `通过 ${service}`,
  open: (title) => `打开 ${title} 的诊断`,
  fixLine: (fix) => `怎么办：${fix}`,
  marketHas: "市场里有提供它的插件：",
  marketNone: "市场里也没有提供它的插件。",
  viewInMarket: "去市场看看",
  cliHint: "命令行里看同样的诊断：",
  levels: { error: "问题", warning: "提醒", info: "说明" },
  codes: {
    "turned-off": { message: "插件已停用。", fix: "打开右上角的开关就会启动。" },
    dormant: { message: "还没启动：用到时才启动（{conditions}）。", fix: "不用处理，满足其中一条时它会自己启动。" },
    "safe-mode": { message: "安全模式（{mode}）这次没有启动它。", fix: "在插件页退出安全模式，或正常重启浮屿。" },
    "bisect-off": { message: "插件二分这一轮把它关了。", fix: "在插件页做完或取消二分。" },
    "optional-service-missing": { message: "可选服务 {service} 现在没有提供方，插件不带它照常运行。", fix: "需要它带来的功能时，安装或打开提供它的插件。" },
    "package-missing": { message: "插件的文件不见了：{reason}", fix: "从市场重新安装；开发插件在它的文件夹里重新运行 fuyu-plugin dev。" },
    "engine-mismatch": { message: "需要浮屿 {range}，当前是 {current}。", fix: "升级浮屿，或等作者发布支持这一版浮屿的插件。" },
    "dev-engine-mismatch": { message: "engines.fuyu 是 {range}，不包括这一版浮屿（{current}）：开发中的插件照常运行，打包后在这一版上装不上。", fix: "在插件文件夹里运行 fuyu-plugin check，按它说的改 engines.fuyu。" },
    "manifest-invalid": { message: "插件的 package.json 没有通过检查：{errors}", fix: "重新安装；开发插件运行 fuyu-plugin check 看具体问题。" },
    "load-rejected": { message: "浮屿没有加载它：{reason}", fix: "重新安装这个插件；开发插件运行 fuyu-plugin check。" },
    "required-plugin-missing": { message: "需要插件 {plugin} {range}，它没有安装。", fix: "到市场安装 {plugin}。" },
    "required-plugin-off": { message: "需要插件 {plugin} {range}，它装了但已停用。", fix: "打开 {plugin}。" },
    "required-plugin-version": { message: "需要插件 {plugin} {range}，装的是 {found}。", fix: "把 {plugin} 更新到符合要求的版本。" },
    "service-missing": { message: "在等服务 {service}，已安装的插件里没有提供它的。", fix: "安装提供它的插件（名字是 @{scope}/…）。" },
    "app-service-missing": { message: "在等服务 {service}，这一版浮屿（{current}）没有它。", fix: "升级浮屿；升级后还是这样，就是插件写错了服务名，交给作者处理。" },
    "service-provider-off": { message: "在等服务 {service}：提供它的 {provider} 已停用。", fix: "打开 {provider}。" },
    "service-provider-failed": { message: "在等服务 {service}：提供它的 {provider} 没有启动（{reason}）。", fix: "先修好 {provider}，打开它的诊断看原因。" },
    "service-provider-waiting": { message: "在等服务 {service}：提供它的 {provider} 自己也在等。", fix: "打开 {provider} 的诊断，看它在等什么。" },
    "service-provider-not-running": { message: "在等服务 {service}：提供它的 {provider} 没在运行（{state}）。", fix: "等 {provider} 启动，或打开它的诊断看原因。" },
    "service-not-provided": { message: "在等服务 {service}：{provider} 在运行，但没有提供它。", fix: "看 {provider} 的日志，或检查插件页里这项服务的开关。" },
    "import-failed": { message: "插件的代码没有加载成功：{error}", fix: "更新或重新安装插件；开发插件重新构建。" },
    "start-failed": { message: "启动时出错：{error}", fix: "在「运行情况」里复制完整报错交给作者；改好后重启插件。" },
    "config-invalid": { message: "配置不符合插件的配置格式：{error}", fix: "在「设置」里改正或重置。" },
    "config-ignored": { message: "保存的设置里有旧版或不合格式的项，已保留但未生效：{keys}", fix: "修改其他设置不会清除它们；等待插件迁移，或在「设置」里重新设置 / 恢复默认设置以清理。" },
    "service-conflict": { message: "服务 {service} 已经由 {provider} 提供。", fix: "停用其中一个。" },
    "service-name-not-allowed": { message: "它不能提供服务 {service}：{error}", fix: "这是插件自身的问题，交给作者处理。" },
    "experimental-undeclared": { message: "它用了实验服务 {service}，但没有声明。", fix: "这是插件自身的问题：作者要在 fuyu.experimental 里声明它。" },
    "permission-restricted": { message: "手动安装的插件受限运行，不能用 ctx.{capability}。", fix: "从市场安装，或在「概览」里信任它。" },
    "permission-denied": { message: "插件进程拒绝了一次访问：{error}", fix: "手动安装的插件受限运行，从市场安装或信任它；不是手动安装的，交给作者处理。" },
    "restricted-host-failed": { message: "受限插件进程没有启动成功：{error}", fix: "在「概览」里信任它以改在主进程运行，或在「运行情况」里复制完整报错反馈。" },
    "service-restricted": { message: "在等服务 {service}：手动安装的插件受限运行，不能使用这项服务。", fix: "从市场安装，或在「概览」里信任它。" },
    "service-out-of-reach": { message: "在等 {service}：它已在主插件进程运行，但当前隔离进程不能直接注入它。", fix: "手动安装的插件从市场安装，或在「概览」里信任它；声明了独立进程的插件不能直接注入 {service}，请联系作者。" },
    "seam-out-of-reach": { message: "在等 {service}：只有主插件进程里的插件用得到它，加在那里的内容不会出现。", fix: "手动安装的插件从市场安装，或在「概览」里信任它；声明了独立进程的插件用不了它，请联系作者。" },
    "network-undeclared": { message: "访问没写进 fuyu.network 的地址被拦下了：{hosts}", fix: "这是插件自身的问题：作者要把这些地址加进 fuyu.network。" },
    "manifest-undeclared": { message: "它注册了 package.json 没声明的东西：{names}", fix: "这是插件自身的问题，市场审核不会放行，交给作者处理。" },
    "paused-errors": { message: "{seconds} 秒内出错 {errors} 次，已暂停，重启浮屿前不会再启动。", fix: "在「运行情况」里看报错；修好后重启插件。" },
    "paused-hang": { message: "它的后台代码超过 {seconds} 秒未响应，已自动隔离停用，内置功能不受影响。", fix: "排查阻塞线程的代码（{reason}），或重启浮屿以恢复运行。" },
    "paused-oom": { message: "它的后台内存超过 {quotaMb} MB 配额，已自动隔离停用，内置功能不受影响。", fix: "降低内存占用（{reason}），或为重型任务声明 isolation: \"process\"。" },
  },
};

export const en: SettingsPluginDiagnosisText = {
  problems: "Why",
  uses: "It depends on",
  usedBy: "Depends on it",
  ok: "Nothing wrong found: the plugin can run.",
  loading: "Diagnosing…",
  offline: "The plugin process is not connected, so there is no diagnosis right now.",
  failed: "The diagnosis did not come back this time; it tries again shortly.",
  usesNothing: "It depends on no other service or plugin.",
  usedByNobody: "No plugin depends on it.",
  optional: "optional",
  fromApp: "Fuyu",
  nobody: "nobody provides it",
  requires: (range) => `needs ${range}`,
  enhances: (range) => `enhances ${range}`,
  through: (service) => `through ${service}`,
  open: (title) => `Open the diagnosis of ${title}`,
  fixLine: (fix) => `What to do: ${fix}`,
  marketHas: "In the market, provided by:",
  marketNone: "No plugin in the market provides it either.",
  viewInMarket: "View in the market",
  cliHint: "The same diagnosis on the command line:",
  levels: { error: "Problem", warning: "Warning", info: "Note" },
  codes: {
    "turned-off": { message: "The plugin is turned off.", fix: "Turn on the switch at the top right to start it." },
    dormant: { message: "Not started yet: it starts when it is needed ({conditions}).", fix: "Nothing to do: it starts by itself when one of these happens." },
    "safe-mode": { message: 'Safe mode "{mode}" kept it off for this run.', fix: "Leave safe mode on the plugins page, or restart Fuyu normally." },
    "bisect-off": { message: "The plugin bisect switched it off for this run.", fix: "Finish or cancel the bisect on the plugins page." },
    "optional-service-missing": { message: "Runs without the optional service {service}: nothing provides it right now.", fix: "If you need what it adds, install or turn on the plugin that provides it." },
    "package-missing": { message: "The plugin's files are missing: {reason}", fix: "Reinstall it from the market; for a development plugin, run fuyu-plugin dev in its folder again." },
    "engine-mismatch": { message: "Needs Fuyu {range}; this is Fuyu {current}.", fix: "Update Fuyu, or wait for a version of the plugin that supports this Fuyu." },
    "dev-engine-mismatch": { message: "engines.fuyu is {range}, which leaves out this Fuyu ({current}): it runs because it is in development, but a packed version will not install here.", fix: "Run fuyu-plugin check in the plugin folder and change engines.fuyu as it says." },
    "manifest-invalid": { message: "Its package.json does not pass the check: {errors}", fix: "Reinstall it; for a development plugin, fuyu-plugin check lists the problems." },
    "load-rejected": { message: "Fuyu did not load it: {reason}", fix: "Reinstall the plugin; for a development plugin, run fuyu-plugin check." },
    "required-plugin-missing": { message: "Needs the plugin {plugin} {range}, which is not installed.", fix: "Install {plugin} from the market." },
    "required-plugin-off": { message: "Needs the plugin {plugin} {range}, which is installed but turned off.", fix: "Turn on {plugin}." },
    "required-plugin-version": { message: "Needs the plugin {plugin} {range}; version {found} is installed.", fix: "Update {plugin} to a version that fits." },
    "service-missing": { message: "Waits for the service {service}, and no installed plugin provides it.", fix: "Install the plugin that provides it (a plugin named @{scope}/…)." },
    "app-service-missing": { message: "Waits for the service {service}, which this Fuyu ({current}) does not have.", fix: "Update Fuyu; if it still waits, the plugin has the service name wrong: tell its author." },
    "service-provider-off": { message: "Waits for the service {service}: {provider} provides it but is turned off.", fix: "Turn on {provider}." },
    "service-provider-failed": { message: "Waits for the service {service}: {provider} provides it but did not start ({reason}).", fix: "Fix {provider} first: open its diagnosis to see why." },
    "service-provider-waiting": { message: "Waits for the service {service}: {provider} provides it but is itself waiting.", fix: "Open the diagnosis of {provider} to see what it waits for." },
    "service-provider-not-running": { message: "Waits for the service {service}: {provider} provides it but is not running ({state}).", fix: "Wait for {provider} to start, or open its diagnosis to see why." },
    "service-not-provided": { message: "Waits for the service {service}: {provider} is running but does not provide it.", fix: "Check the log of {provider}, or its switch for this service on the plugins page." },
    "import-failed": { message: "The plugin's code did not load: {error}", fix: "Update or reinstall the plugin; build a development plugin again." },
    "start-failed": { message: "It failed while starting: {error}", fix: "Copy the whole error from Activity for the author; restart the plugin once it is fixed." },
    "config-invalid": { message: "Its configuration does not fit the plugin's format: {error}", fix: "Correct or reset it in Settings." },
    "config-ignored": { message: "Saved settings contain legacy or invalid keys that are preserved without taking effect: {keys}", fix: "Changing other settings keeps them intact; wait for the plugin to migrate, or update / reset defaults in Settings to clear them." },
    "service-conflict": { message: "The service {service} is already provided by {provider}.", fix: "Turn off one of the two." },
    "service-name-not-allowed": { message: "It may not provide the service {service}: {error}", fix: "This is a problem in the plugin itself: tell its author." },
    "experimental-undeclared": { message: "It uses the experimental service {service} without declaring it.", fix: "This is a problem in the plugin itself: the author has to declare it in fuyu.experimental." },
    "permission-restricted": { message: "Installed by hand, so it runs restricted and may not use ctx.{capability}.", fix: "Install it from the market, or trust it in Overview." },
    "permission-denied": { message: "The plugin process refused an access: {error}", fix: "A plugin installed by hand runs restricted: install it from the market or trust it; otherwise tell its author." },
    "restricted-host-failed": { message: "The restricted plugin process did not start: {error}", fix: "Trust it in Overview to run it in the main process, or copy the whole error from Activity and report it." },
    "service-restricted": { message: "Waits for the service {service}: a plugin installed by hand runs restricted and may not use it.", fix: "Install it from the market, or trust it in Overview." },
    "service-out-of-reach": { message: "Waits for {service}, which is running in the main plugin process but cannot be injected in this isolated process.", fix: "If you installed it by hand, install it from the market or trust it in Overview. A plugin with its own process cannot inject {service}: tell its author." },
    "seam-out-of-reach": { message: "Waits for {service}, which only plugins in the main plugin process can reach, so what it adds there stays off.", fix: "If you installed it by hand, install it from the market or trust it in Overview. A plugin that asks for its own process cannot use it: tell its author." },
    "network-undeclared": { message: "Requests to addresses not in fuyu.network were blocked: {hosts}", fix: "This is a problem in the plugin itself: the author has to add these addresses to fuyu.network." },
    "manifest-undeclared": { message: "It registers things its package.json does not declare: {names}", fix: "This is a problem in the plugin itself and the market review rejects it: tell its author." },
    "paused-errors": { message: "Paused after {errors} errors within {seconds} s; it stays off until Fuyu restarts.", fix: "See the error in Activity; restart the plugin once it is fixed." },
    "paused-hang": { message: "Paused because its background code stopped responding for over {seconds} s; built-in features were kept safe.", fix: "Fix the blocking loop ({reason}) or restart Fuyu to run it again." },
    "paused-oom": { message: "Paused because its background heap exceeded its {quotaMb} MB quota; built-in features were kept safe.", fix: "Reduce memory usage ({reason}) or declare isolation: \"process\" for heavy workloads." },
  },
};
