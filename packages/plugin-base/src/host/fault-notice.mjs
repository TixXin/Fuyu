function pickDisplayName(displayName, pluginId, chinese) {
  if (typeof displayName === "string" && displayName.trim()) return displayName.trim().slice(0, 40);
  if (displayName && typeof displayName === "object") {
    const chosen = chinese ? (displayName["zh-CN"] ?? displayName.en) : (displayName.en ?? displayName["zh-CN"]);
    if (typeof chosen === "string" && chosen.trim()) return chosen.trim().slice(0, 40);
  }
  return pluginId;
}

function faultCopy(name, kind, chinese) {
  if (kind === "hang") {
    return chinese
      ? {
          title: `插件「${name}」无响应，已自动停用`,
          detail: "它的后台代码长时间占住线程，浮屿已将它隔离停用，内置功能和其他插件不受影响。可在 设置 → 插件 中查看或重启。",
        }
      : {
          title: `Plugin "${name}" stopped responding and was turned off`,
          detail: "Its background code blocked its worker thread, so Fuyu isolated and paused it while keeping built-in features running.",
        };
  }
  if (kind === "oom") {
    return chinese
      ? {
          title: `插件「${name}」内存超限，已自动停用`,
          detail: "它的后台内存超出配额，浮屿已将它隔离停用，内置功能和其他插件不受影响。可在 设置 → 插件 中查看或重启。",
        }
      : {
          title: `Plugin "${name}" ran out of memory and was turned off`,
          detail: "Its background heap exceeded its quota, so Fuyu isolated and paused it while keeping built-in features running.",
        };
  }
  return chinese
    ? {
        title: `插件「${name}」异常退出，已自动停用`,
        detail: "它的独立运行环境异常退出，浮屿已将它暂停，内置功能和其他插件不受影响。可在 设置 → 插件 中查看或重启。",
      }
    : {
        title: `Plugin "${name}" exited unexpectedly and was turned off`,
        detail: "Its isolated runtime exited unexpectedly, so Fuyu paused it while keeping built-in features running.",
      };
}

export class FaultNotifier {
  constructor({ rpc = null, getIslandControl = () => null, getLocale = () => "zh-CN", onNotified = null } = {}) {
    this.rpc = rpc;
    this.getIslandControl = getIslandControl;
    this.getLocale = getLocale;
    this.onNotified = onNotified;
    this.notified = new Set();
  }

  reset(pluginId) {
    this.notified.delete(pluginId);
  }

  async notify({ pluginId, displayName = null, kind = "crash" }) {
    if (typeof pluginId !== "string" || !pluginId) return { notified: false };
    const key = `${pluginId}:${kind}`;
    if (this.notified.has(key)) return { notified: false, duplicate: true };
    this.notified.add(key);

    const locale = String(this.getLocale?.() ?? "zh-CN");
    const chinese = locale.toLowerCase().startsWith("zh");
    const name = pickDisplayName(displayName, pluginId, chinese);
    const { title, detail } = faultCopy(name, kind, chinese);

    let route = "island";
    let shown = false;
    if (this.rpc && typeof this.rpc.call === "function") {
      try {
        const pushed = await this.rpc.call("reminders.push", {
          pluginId,
          reminder: {
            id: `fault-${kind}`,
            source: name,
            icon: "flag",
            title,
            detail,
            snoozable: false,
          },
        });
        if (pushed && typeof pushed === "object" && typeof pushed.route === "string") {
          route = pushed.route;
          shown = Boolean(pushed.shown);
        }
      } catch {
        route = "island";
      }
    }

    if (route === "island") {
      const islandControl = this.getIslandControl?.();
      if (islandControl && typeof islandControl.notify === "function") {
        shown = await islandControl.notify({
          pluginId,
          pluginName: name,
          kind,
          tone: "warning",
          title,
          detail,
        });
      }
    }

    const record = { pluginId, pluginName: name, kind, route, shown, title, detail, at: Date.now() };
    this.onNotified?.(record);
    return { notified: true, ...record };
  }
}
