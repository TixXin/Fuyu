import { adaptViewForSurface } from "./capabilities.mjs";
import { VIEW_PROTOCOL_VERSION, isPlainObject, normalizeTone, resolveViewText } from "./protocol.mjs";

function clean(fields) {
  return Object.fromEntries(Object.entries(fields).filter(([, value]) => value !== undefined));
}

function unifiedIconToSimpleName(icon) {
  if (typeof icon === "string" && /^[a-z][a-z0-9-]{0,31}$/.test(icon)) return icon;
  if (isPlainObject(icon) && typeof icon.name === "string" && /^[a-z][a-z0-9-]{0,31}$/.test(icon.name)) {
    return icon.name;
  }
  return undefined;
}

function unifiedToneToCard(tone) {
  const norm = normalizeTone(tone, "neutral");
  if (norm === "info") return "accent";
  return norm;
}

function methodFromAction(action) {
  if (!isPlainObject(action?.dispatch)) return null;
  if (action.dispatch.kind === "callback") return action.dispatch.action;
  if (action.dispatch.kind === "command") return action.dispatch.command;
  return null;
}

export function fromMobileCard(legacyCard, options = {}) {
  if (!isPlainObject(legacyCard) || typeof legacyCard.kind !== "string") {
    throw new Error("fromMobileCard requires a legacy MobileCard object");
  }
  let block;
  if (legacyCard.kind === "status") {
    block = clean({
      type: "metric",
      value: legacyCard.value,
      label: legacyCard.title ?? options.title ?? "",
      caption: legacyCard.caption,
      icon: legacyCard.icon ? { name: legacyCard.icon } : undefined,
      tone: legacyCard.tone === undefined ? undefined : normalizeTone(legacyCard.tone),
      staleAfterMs: legacyCard.staleAfterMs,
    });
  } else if (legacyCard.kind === "list") {
    block = clean({
      type: "list",
      items: (legacyCard.items ?? []).map((item) =>
        clean({
          id: item.id,
          title: item.title,
          subtitle: item.caption,
          icon: item.icon ? { name: item.icon } : undefined,
          actions: item.action
            ? [
                {
                  id: item.action.method,
                  title: item.action.label,
                  primary: true,
                  dispatch: { kind: "callback", action: item.action.method },
                },
              ]
            : undefined,
        }),
      ),
    });
  } else if (legacyCard.kind === "controls") {
    block = clean({
      type: "controls",
      items: (legacyCard.controls ?? []).map((ctrl) => {
        const action = {
          id: ctrl.method,
          title: ctrl.label,
          dispatch: { kind: "callback", action: ctrl.method },
        };
        if (ctrl.kind === "toggle") return { kind: "toggle", id: ctrl.id, label: ctrl.label, value: ctrl.value === true, action };
        if (ctrl.kind === "slider") {
          return clean({ kind: "slider", id: ctrl.id, label: ctrl.label, value: ctrl.value, min: ctrl.min, max: ctrl.max, step: ctrl.step, action });
        }
        return { kind: "button", id: ctrl.id, label: ctrl.label, action };
      }),
    });
  } else {
    throw new Error(`unsupported legacy MobileCard kind "${legacyCard.kind}"`);
  }
  return clean({
    protocol: VIEW_PROTOCOL_VERSION,
    id: options.id,
    title: legacyCard.title ?? options.title,
    staleAfterMs: legacyCard.staleAfterMs,
    safetyLevel: options.safetyLevel,
    block,
  });
}

export function toMobileCard(viewDoc, locale = "zh-CN") {
  const adapted = adaptViewForSurface(viewDoc, "mobile", { locale });
  const warnings = [...adapted.warnings];
  const block = adapted.view.block;
  const title = resolveViewText(adapted.view.title, locale) || undefined;
  const staleAfterMs = adapted.view.staleAfterMs ?? (block.type === "metric" ? block.staleAfterMs : undefined);

  if (block.type === "metric") {
    return {
      card: clean({
        kind: "status",
        title: title ?? (resolveViewText(block.label, locale) || undefined),
        value: resolveViewText(block.value, locale),
        caption: resolveViewText(block.caption, locale) || undefined,
        icon: unifiedIconToSimpleName(block.icon),
        tone: unifiedToneToCard(block.tone),
        staleAfterMs,
      }),
      warnings,
    };
  }
  if (block.type === "list") {
    const rawItems = Array.isArray(block.items) ? block.items : (block.sections ?? []).flatMap((sec) => sec.items ?? []);
    return {
      card: clean({
        kind: "list",
        title,
        staleAfterMs,
        items: rawItems.map((item, i) => {
          const firstAction = item.actions?.[0];
          const method = methodFromAction(firstAction);
          if (firstAction && !method) {
            warnings.push({
              path: `block.items[${i}].actions[0]`,
              code: "mobile-action-omitted",
              message: `mobile list items require callback or command actions; dropped "${firstAction.dispatch.kind}"`,
              surface: "mobile",
            });
          }
          return clean({
            id: item.id,
            title: resolveViewText(item.title, locale),
            caption: resolveViewText(item.subtitle, locale) || undefined,
            icon: unifiedIconToSimpleName(item.icon),
            action: method ? { method, label: resolveViewText(firstAction.title, locale, firstAction.id) } : undefined,
          });
        }),
      }),
      warnings,
    };
  }
  const controls = [];
  for (let i = 0; i < (block.items ?? []).length; i += 1) {
    const ctrl = block.items[i];
    const method = methodFromAction(ctrl.action);
    if (!method) {
      warnings.push({
        path: `block.items[${i}].action`,
        code: "mobile-control-omitted",
        message: `mobile controls require callback or command actions; dropped "${ctrl.id}"`,
        surface: "mobile",
      });
      continue;
    }
    const label = resolveViewText(ctrl.label, locale, ctrl.id);
    if (ctrl.kind === "toggle") controls.push({ kind: "toggle", id: ctrl.id, label, method, value: ctrl.value === true });
    else if (ctrl.kind === "slider") controls.push(clean({ kind: "slider", id: ctrl.id, label, method, value: ctrl.value, min: ctrl.min, max: ctrl.max, step: ctrl.step }));
    else controls.push({ kind: "button", id: ctrl.id, label, method });
  }
  return { card: clean({ kind: "controls", title, staleAfterMs, controls }), warnings };
}

export function fromTrayCard(legacyCard, options = {}) {
  if (!isPlainObject(legacyCard) || typeof legacyCard.kind !== "string") {
    throw new Error("fromTrayCard requires a legacy TrayCard object");
  }
  let block;
  if (legacyCard.kind === "status") {
    block = clean({
      type: "metric",
      value: legacyCard.value,
      label: legacyCard.title ?? options.title ?? "",
      caption: legacyCard.caption,
      tone: legacyCard.tone === undefined ? undefined : normalizeTone(legacyCard.tone),
    });
  } else if (legacyCard.kind === "list") {
    block = clean({
      type: "list",
      items: (legacyCard.items ?? []).map((item) =>
        clean({
          id: item.id,
          title: item.title,
          subtitle: item.caption,
          actions: item.action?.command
            ? [
                {
                  id: item.action.command,
                  title: item.action.label,
                  primary: true,
                  dispatch: { kind: "command", command: item.action.command },
                },
              ]
            : undefined,
        }),
      ),
    });
  } else if (legacyCard.kind === "controls") {
    block = clean({
      type: "controls",
      items: (legacyCard.controls ?? []).map((ctrl) => ({
        kind: "button",
        id: ctrl.id,
        label: ctrl.label,
        action: { id: ctrl.command, title: ctrl.label, dispatch: { kind: "command", command: ctrl.command } },
      })),
    });
  } else {
    throw new Error(`unsupported legacy TrayCard kind "${legacyCard.kind}"`);
  }
  return clean({
    protocol: VIEW_PROTOCOL_VERSION,
    id: options.id,
    title: legacyCard.title ?? options.title,
    block,
  });
}

export function toTrayCard(viewDoc, locale = "zh-CN") {
  const adapted = adaptViewForSurface(viewDoc, "tray", { locale });
  const warnings = [...adapted.warnings];
  const block = adapted.view.block;
  const title = resolveViewText(adapted.view.title, locale) || undefined;

  if (block.type === "metric") {
    return {
      card: clean({
        kind: "status",
        title: title ?? (resolveViewText(block.label, locale) || undefined),
        value: resolveViewText(block.value, locale),
        caption: resolveViewText(block.caption, locale) || undefined,
        tone: unifiedToneToCard(block.tone),
      }),
      warnings,
    };
  }
  if (block.type === "list") {
    const rawItems = Array.isArray(block.items) ? block.items : (block.sections ?? []).flatMap((sec) => sec.items ?? []);
    return {
      card: clean({
        kind: "list",
        title,
        items: rawItems.map((item, i) => {
          const first = item.actions?.[0];
          const command = first?.dispatch?.kind === "command" ? first.dispatch.command : null;
          if (first && !command) {
            warnings.push({
              path: `block.items[${i}].actions[0]`,
              code: "tray-action-command-required",
              message: `tray list items only dispatch command actions; omitted "${first.dispatch.kind}"`,
              surface: "tray",
            });
          }
          return clean({
            id: item.id,
            title: resolveViewText(item.title, locale),
            caption: resolveViewText(item.subtitle, locale) || undefined,
            action: command ? { command, label: resolveViewText(first.title, locale, first.id) } : undefined,
          });
        }),
      }),
      warnings,
    };
  }
  const controls = [];
  for (let i = 0; i < (block.items ?? []).length; i += 1) {
    const ctrl = block.items[i];
    if (ctrl.kind !== "button") continue;
    const command = ctrl.action?.dispatch?.kind === "command" ? ctrl.action.dispatch.command : null;
    if (!command) {
      warnings.push({
        path: `block.items[${i}].action`,
        code: "tray-control-command-required",
        message: `tray controls require command actions; omitted "${ctrl.id}"`,
        surface: "tray",
      });
      continue;
    }
    controls.push({ id: ctrl.id, label: resolveViewText(ctrl.label, locale, ctrl.id), command });
  }
  if (controls.length === 0) {
    warnings.push({
      path: "block",
      code: "tray-controls-fallback",
      message: "tray controls card had no command buttons left; downgraded to status summary",
      surface: "tray",
    });
    return {
      card: clean({
        kind: "status",
        title,
        value: title ?? "View",
        caption: locale.startsWith("zh") ? "请在主面板执行此控件操作" : "Open main panel for controls",
        tone: "neutral",
      }),
      warnings,
    };
  }
  return { card: clean({ kind: "controls", title, controls }), warnings };
}
