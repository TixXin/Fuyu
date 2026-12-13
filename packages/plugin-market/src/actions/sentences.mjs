const say = (zh, en) => ({ "zh-CN": zh, en });

export const NOTHING_ELSE = say(
  "只在本机处理文字、显示结果，不连网，也不改动别的东西",
  "Only works on the text on this computer and shows the result; it does not go online or change anything",
);

const AI_NOTE = say("用「AI 服务」里选的模型，可能在云端", "the model chosen in AI services, which may be in the cloud");

export function stepSentences(step, { carries, host, line, secrets }) {
  switch (step.type) {
    case "copy":
      return [say("会把结果复制到剪贴板", "Copies the result to the clipboard")];
    case "paste":
      return [step.enter === true ? say("会把文字粘贴到当前窗口并按回车", "Pastes text into the active window and presses Enter") : say("会把文字粘贴到当前窗口", "Pastes text into the active window")];
    case "openUrl":
      if (host === null) return [say("会打开邮件程序写一封新邮件", "Opens your mail app with a new message")];
      return [carries ? say(`会把你的文字放进网址，用浏览器打开 ${host}`, `Opens ${host} in your browser with your text in the address`) : say(`会用浏览器打开 ${host}`, `Opens ${host} in your browser`)];
    case "todo":
      return [say("会加一条待办", "Adds a to-do")];
    case "note":
      return [say("会在今天的笔记里追加文字", "Appends text to today's note")];
    case "http":
      return [
        carries ? say(`会把你的文字发给 ${host}`, `Sends your text to ${host}`) : say(`会连接 ${host}`, `Connects to ${host}`),
        ...secrets.map((name) => say(`会把你存的密钥「${name}」发给 ${host}`, `Sends your saved key "${name}" to ${host}`)),
      ];
    case "ai":
      return [
        carries
          ? say(`会把你的文字交给 AI（${AI_NOTE["zh-CN"]}）`, `Gives your text to AI (${AI_NOTE.en})`)
          : say(`会调用 AI（${AI_NOTE["zh-CN"]}）`, `Uses AI (${AI_NOTE.en})`),
      ];
    case "command":
      return [
        carries
          ? say(`会把你的文字交给插件 ${step.plugin} 的命令 ${step.command}`, `Passes your text to the command ${step.command} of the plugin ${step.plugin}`)
          : say(`会调用插件 ${step.plugin} 的命令 ${step.command}`, `Runs the command ${step.command} of the plugin ${step.plugin}`),
      ];
    case "run":
      return [say(`会在你的电脑上运行：${line}`, `Runs on your computer: ${line}`)];
    case "service":
      return [
        carries
          ? say(`会把你的数据交给服务 ${step.service} 的 ${step.method}`, `Passes your data to ${step.method} on service ${step.service}`)
          : say(`会调用服务 ${step.service} 的 ${step.method}`, `Calls ${step.method} on service ${step.service}`),
      ];
    case "intent":
      return [
        step.plugin && step.command
          ? say(`会把数据分发给插件 ${step.plugin} 的命令 ${step.command}`, `Dispatches data to command ${step.command} of plugin ${step.plugin}`)
          : say("会通过语义总线把数据分发给兼容插件", "Dispatches data through the semantic intent bus to a compatible plugin"),
      ];
    default:
      return [];
  }
}
