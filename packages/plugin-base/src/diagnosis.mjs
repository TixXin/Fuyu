export const DIAGNOSIS_LEVELS = Object.freeze(["error", "warning", "info"]);

const code = (level, en, zh) => Object.freeze({ level, en: Object.freeze(en), "zh-CN": Object.freeze(zh) });

export const DIAGNOSIS = Object.freeze({
  "turned-off": code(
    "info",
    { message: "The plugin is turned off.", fix: "Turn it on in Settings → Plugins." },
    { message: "插件已停用。", fix: "在 设置 → 插件 里打开它。" },
  ),
  dormant: code(
    "info",
    { message: "Not started yet: it starts when it is needed ({conditions}).", fix: "Nothing to do: it starts by itself when one of these happens." },
    { message: "还没启动：用到时才启动（{conditions}）。", fix: "不用处理，满足其中一条时它会自己启动。" },
  ),
  "safe-mode": code(
    "info",
    { message: 'Safe mode "{mode}" keeps this plugin off for this run.', fix: "Leave safe mode on the plugins page, or restart Fuyu normally." },
    { message: "安全模式（{mode}）这次没有启动它。", fix: "在插件页退出安全模式，或正常重启浮屿。" },
  ),
  "bisect-off": code(
    "info",
    { message: "The plugin bisect switched it off for this run.", fix: "Finish or cancel the bisect on the plugins page." },
    { message: "插件二分这一轮把它关了。", fix: "在插件页做完或取消二分。" },
  ),
  "optional-service-missing": code(
    "info",
    { message: "Runs without the optional service {service}: nothing provides it right now.", fix: "If you need what it adds, install or turn on the plugin that provides {service}." },
    { message: "可选服务 {service} 现在没有提供方，插件不带它照常运行。", fix: "需要它带来的功能时，安装或打开提供 {service} 的插件。" },
  ),
  "package-missing": code(
    "error",
    { message: "The plugin's files are missing: {reason}", fix: "Reinstall it from the market; for a development plugin, run fuyu-plugin dev in its folder again." },
    { message: "插件的文件不见了：{reason}", fix: "从市场重新安装；开发插件在它的文件夹里重新运行 fuyu-plugin dev。" },
  ),
  "engine-mismatch": code(
    "error",
    { message: "Needs Fuyu {range}; this is Fuyu {current}.", fix: "Update Fuyu, or install a version of the plugin whose engines.fuyu allows {current}. Authors: set the lower bound of engines.fuyu to the oldest Fuyu that has every interface the plugin uses." },
    { message: "需要浮屿 {range}，当前是 {current}。", fix: "升级浮屿，或安装 engines.fuyu 包含 {current} 的插件版本。作者：把 engines.fuyu 的下限改成插件用到的接口都已具备的最早版本。" },
  ),
  "dev-engine-mismatch": code(
    "warning",
    { message: "engines.fuyu is {range}, which leaves out this Fuyu ({current}): it runs because it is a development plugin, but a packed version will not install here.", fix: "Run fuyu-plugin check: it says how high the lower bound must be for the interfaces the plugin uses. Usually write what create-fuyu-plugin writes." },
    { message: "engines.fuyu 是 {range}，不包括这一版浮屿（{current}）：开发插件照常运行，打包后在这一版上装不上。", fix: "运行 fuyu-plugin check，它会说用到的接口要求下限至少多高；一般写脚手架写的那个范围。" },
  ),
  "manifest-invalid": code(
    "error",
    { message: "Its package.json does not pass the check: {errors}", fix: "Run fuyu-plugin check in the plugin folder, fix what it lists and build again." },
    { message: "它的 package.json 没有通过检查：{errors}", fix: "在插件文件夹里运行 fuyu-plugin check，按列出的问题改好再构建。" },
  ),
  "load-rejected": code(
    "error",
    { message: "Fuyu did not load it: {reason}", fix: "Run fuyu-plugin check in the plugin folder; if its files were changed by hand, reinstall it." },
    { message: "浮屿没有加载它：{reason}", fix: "在插件文件夹里运行 fuyu-plugin check；文件被手动改过就重新安装。" },
  ),
  "required-plugin-missing": code(
    "error",
    { message: "Needs the plugin {plugin} {range}, which is not installed.", fix: "Install {plugin} from the market." },
    { message: "需要插件 {plugin} {range}，它没有安装。", fix: "从市场安装 {plugin}。" },
  ),
  "required-plugin-off": code(
    "error",
    { message: "Needs the plugin {plugin} {range}, which is installed but turned off.", fix: "Turn on {plugin} in Settings → Plugins." },
    { message: "需要插件 {plugin} {range}，它装了但已停用。", fix: "在 设置 → 插件 里打开 {plugin}。" },
  ),
  "required-plugin-version": code(
    "error",
    { message: "Needs the plugin {plugin} {range}; version {found} is installed.", fix: "Update {plugin} to a version in {range}." },
    { message: "需要插件 {plugin} {range}，装的是 {found}。", fix: "把 {plugin} 更新到 {range} 里的版本。" },
  ),
  "service-missing": code(
    "error",
    { message: "Waits for the service {service}, and no installed plugin provides it.", fix: 'Install the plugin that provides {service} (a plugin named @{scope}/…). Authors: if the plugin can run without it, make it optional in both places, "{service}": { required: false } in the inject of the host code and fuyu.inject.optional in package.json, and handle its calls failing while nothing provides it.' },
    { message: "在等服务 {service}，已安装的插件里没有提供它的。", fix: "安装提供 {service} 的插件（名字是 @{scope}/…）。作者：插件没有它也能运行的话，两处都改成可选：宿主代码的 inject 里写 \"{service}\": { required: false }，package.json 里把它从 fuyu.inject.required 挪到 fuyu.inject.optional；没有提供方时对它的调用会失败，代码要接住。" },
  ),
  "app-service-missing": code(
    "error",
    { message: "Waits for the service {service}, which this Fuyu ({current}) does not have.", fix: 'Update Fuyu, or check how the name is spelled. Authors: raise engines.fuyu to the version that added {service}, or make it optional in both places, "{service}": { required: false } in the inject of the host code and fuyu.inject.optional in package.json, and have the code work without it.' },
    { message: "在等服务 {service}，这一版浮屿（{current}）没有它。", fix: "升级浮屿，或核对服务名的拼写。作者：把 engines.fuyu 提到加入 {service} 的那一版；或者两处都改成可选：宿主代码的 inject 里写 \"{service}\": { required: false }，package.json 里把它挪到 fuyu.inject.optional，代码里处理它不在的情况。" },
  ),
  "service-provider-off": code(
    "error",
    { message: "Waits for the service {service}: {provider} provides it but is turned off.", fix: "Turn on {provider} in Settings → Plugins." },
    { message: "在等服务 {service}：提供它的 {provider} 已停用。", fix: "在 设置 → 插件 里打开 {provider}。" },
  ),
  "service-provider-failed": code(
    "error",
    { message: "Waits for the service {service}: {provider} provides it but did not start ({reason}).", fix: "Fix {provider} first; fuyu-plugin diag {provider} shows why it did not start." },
    { message: "在等服务 {service}：提供它的 {provider} 没有启动（{reason}）。", fix: "先修好 {provider}；fuyu-plugin diag {provider} 能看到它为什么没启动。" },
  ),
  "service-provider-waiting": code(
    "error",
    { message: "Waits for the service {service}: {provider} provides it but is itself waiting.", fix: "See what {provider} waits for: fuyu-plugin diag {provider}." },
    { message: "在等服务 {service}：提供它的 {provider} 自己也在等。", fix: "看 {provider} 在等什么：fuyu-plugin diag {provider}。" },
  ),
  "service-provider-not-running": code(
    "error",
    { message: "Waits for the service {service}: {provider} provides it but is not running ({state}).", fix: "Wait for {provider} to start, or see its diagnosis: fuyu-plugin diag {provider}." },
    { message: "在等服务 {service}：提供它的 {provider} 没在运行（{state}）。", fix: "等 {provider} 启动，或看它的诊断：fuyu-plugin diag {provider}。" },
  ),
  "service-not-provided": code(
    "error",
    { message: "Waits for the service {service}: {provider} is running but does not provide it.", fix: "{provider} declares {service} but did not provide it, or its switch for that service is off: check its log and its service switches on the plugins page." },
    { message: "在等服务 {service}：{provider} 在运行，但没有提供它。", fix: "{provider} 声明了 {service} 却没提供，或者这项服务的开关关了：看它的日志和插件页里的服务开关。" },
  ),
  "import-failed": code(
    "error",
    { message: "Its code did not load: {error}", fix: "Build the plugin again (fuyu-plugin build); the error names the file and line." },
    { message: "它的代码没有加载成功：{error}", fix: "重新构建插件（fuyu-plugin build）；报错里写着出错的文件和行。" },
  ),
  "start-failed": code(
    "error",
    { message: "It failed while starting: {error}", fix: "Fix the error in the plugin's host code (fuyu-plugin logs shows the whole stack), then restart it from its detail page." },
    { message: "启动时出错：{error}", fix: "改好插件宿主部分的这个错误（fuyu-plugin logs 能看到完整堆栈），再在详情页重启它。" },
  ),
  "config-invalid": code(
    "error",
    { message: "Its configuration does not pass the plugin's schema: {error}", fix: "Correct or reset the values in the plugin's settings. Authors: check that the schema's defaults pass it." },
    { message: "它的配置不符合插件的配置格式：{error}", fix: "在插件设置里改正或重置这些值。作者：确认配置格式的默认值能通过校验。" },
  ),
  "config-ignored": code(
    "warning",
    { message: "Its saved settings have values the schema rejects, so the defaults are used for: {keys}", fix: "Set them again in the plugin's settings, or reset its settings." },
    { message: "保存的设置里有不合格式的值，这几项改用默认值：{keys}", fix: "在插件设置里重新设置，或重置它的设置。" },
  ),
  "service-conflict": code(
    "error",
    { message: "The service {service} is already provided by {provider}.", fix: "Turn off one of the two. Authors: to replace a built-in service, list it in fuyu.replaces." },
    { message: "服务 {service} 已经由 {provider} 提供。", fix: "停用其中一个。作者：要替换内置服务，把它写进 fuyu.replaces。" },
  ),
  "service-name-not-allowed": code(
    "error",
    { message: "It may not provide the service {service}: {error}", fix: "Rename the service after the plugin's scope (<scope>.<name>/v1) in both defineService() and fuyu.provides; to replace a built-in service, list it in fuyu.replaces." },
    { message: "它不能提供服务 {service}：{error}", fix: "按插件的 scope 给服务改名（<scope>.<name>/v1），defineService() 和 fuyu.provides 里都要改；要替换内置服务，把它写进 fuyu.replaces。" },
  ),
  "experimental-undeclared": code(
    "error",
    { message: "It uses the experimental service {service} without declaring it.", fix: 'Add "{service}" to fuyu.experimental in package.json and build again. The market does not take plugins that use experimental services.' },
    { message: "它用了实验服务 {service}，但没有声明。", fix: "在 package.json 的 fuyu.experimental 里加上 \"{service}\"，再重新构建。市场不收用实验服务的插件。" },
  ),
  "permission-restricted": code(
    "error",
    { message: "Installed by hand, so it runs restricted and may not use ctx.{capability}.", fix: "Install it from the market, or trust it on its detail page." },
    { message: "手动安装的插件受限运行，不能用 ctx.{capability}。", fix: "从市场安装，或在它的详情页信任它。" },
  ),
  "permission-denied": code(
    "error",
    { message: "The plugin host refused an access: {error}", fix: "Keep files under ctx.dataDir and call other plugins through services. A plugin installed by hand runs restricted: install it from the market or trust it." },
    { message: "插件进程拒绝了一次访问：{error}", fix: "文件放在 ctx.dataDir 下，调别的插件走服务。手动安装的插件受限运行：从市场安装或信任它。" },
  ),
  "restricted-host-failed": code(
    "error",
    { message: "The restricted plugin process did not start: {error}", fix: "Trust it on its detail page to run it in the main process, or copy the error from Activity and report it." },
    { message: "受限插件进程没有启动成功：{error}", fix: "在它的详情页信任它以改在主进程运行，或在「运行情况」里复制报错反馈。" },
  ),
  "service-restricted": code(
    "error",
    { message: "Waits for the service {service}: a plugin installed by hand runs restricted and may not use it.", fix: "Install it from the market, or trust it on its detail page." },
    { message: "在等服务 {service}：手动安装的插件受限运行，不能使用这项服务。", fix: "从市场安装，或在它的详情页信任它。" },
  ),
  "service-out-of-reach": code(
    "error",
    { message: "Waits for {service}, which is running in the main plugin host but cannot be injected in this isolated process.", fix: "A plugin installed by hand: install it from the market, or trust it on its detail page. Authors: a plugin with isolation: \"process\" cannot inject {service}; use ctx.extensions or a service instead." },
    { message: "在等 {service}：它已在主插件宿主运行，但当前隔离进程不能直接注入它。", fix: "手动安装的插件：从市场安装，或在它的详情页信任它。作者：声明了 isolation: \"process\" 的插件不能直接注入 {service}，请改用 ctx.extensions 或服务接口。" },
  ),
  "seam-out-of-reach": code(
    "warning",
    { message: "Waits for {service}, which only plugins in the main plugin host can reach, so what it adds there stays off.", fix: "A plugin installed by hand: install it from the market, or trust it on its detail page. Authors: a plugin with isolation: \"process\" cannot use {service}; take the setting out, or contribute through ctx.extensions." },
    { message: "在等 {service}：只有主插件宿主里的插件用得到它，加在那里的内容不会出现。", fix: "手动安装的插件：从市场安装，或在它的详情页信任它。作者：isolation: \"process\" 的插件用不了 {service}，去掉这个设置，或改用 ctx.extensions 登记。" },
  ),
  "network-undeclared": code(
    "warning",
    { message: "Requests to addresses not in fuyu.network were blocked: {hosts}", fix: "Add these addresses to fuyu.network in package.json and build again." },
    { message: "访问没写进 fuyu.network 的地址被拦下了：{hosts}", fix: "把这些地址加进 package.json 的 fuyu.network，再重新构建。" },
  ),
  "manifest-undeclared": code(
    "warning",
    { message: "It registers things package.json does not declare: {names}", fix: "Declare them in fuyu.provides, fuyu.client or fuyu.commands and build again; the market review rejects undeclared ones." },
    { message: "它注册了 package.json 没声明的东西：{names}", fix: "写进 fuyu.provides、fuyu.client 或 fuyu.commands，再重新构建；市场审核会拒绝没声明的。" },
  ),
  "paused-errors": code(
    "error",
    { message: "Paused after {errors} errors within {seconds} s; it stays off until Fuyu restarts.", fix: "Fix the error ({reason}), then restart the plugin from its detail page." },
    { message: "{seconds} 秒内出错 {errors} 次，已暂停，重启浮屿前不会再启动。", fix: "修好这个错误（{reason}），再在详情页重启插件。" },
  ),
  "paused-hang": code(
    "error",
    { message: "Paused because its background code stopped responding for over {seconds} s; built-in features were kept safe.", fix: "Fix the blocking loop ({reason}) or restart Fuyu to run it again." },
    { message: "它的后台代码超过 {seconds} 秒未响应，已自动隔离停用，内置功能不受影响。", fix: "排查阻塞线程的代码（{reason}），或重启浮屿以恢复运行。" },
  ),
  "paused-oom": code(
    "error",
    { message: "Paused because its background heap exceeded its {quotaMb} MB quota; built-in features were kept safe.", fix: "Reduce memory usage ({reason}) or declare isolation: \"process\" for heavy workloads." },
    { message: "它的后台内存超过 {quotaMb} MB 配额，已自动隔离停用，内置功能不受影响。", fix: "降低内存占用（{reason}），或为重型任务声明 isolation: \"process\"。" },
  ),
});

export const DIAGNOSIS_NOTES = Object.freeze({
  "market-has": Object.freeze({ en: "The market has {plugins}, which provides it.", "zh-CN": "市场里的 {plugins} 提供它。" }),
  "market-none": Object.freeze({ en: "No plugin in the market provides it either.", "zh-CN": "市场里也没有提供它的插件。" }),
});

function textOf(value) {
  if (Array.isArray(value)) return value.map(textOf).join(", ");
  if (value === null || value === undefined) return "?";
  return String(value);
}

export function fillDiagnosis(template, params = {}) {
  return template.replace(/\{([a-zA-Z]+)\}/g, (match, key) => (Object.hasOwn(params, key) ? textOf(params[key]) : match));
}

export function explainProblem(problem, locale = "en") {
  const entry = DIAGNOSIS[problem?.code];
  if (!entry) return { code: String(problem?.code ?? "unknown"), level: "error", message: String(problem?.message ?? problem?.code ?? ""), fix: "" };
  const text = entry[locale === "zh-CN" ? "zh-CN" : "en"];
  return { code: problem.code, level: entry.level, message: fillDiagnosis(text.message, problem), fix: fillDiagnosis(text.fix, problem) };
}

export function diagnosisNote(note, params = {}, locale = "en") {
  const entry = DIAGNOSIS_NOTES[note];
  return entry ? fillDiagnosis(entry[locale === "zh-CN" ? "zh-CN" : "en"], params) : "";
}
