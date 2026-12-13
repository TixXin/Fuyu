import {
  VIEW_PROTOCOL_VERSION,
  isPlainObject,
  normalizeTone,
  normalizeViewIcon,
  resolveViewText,
} from "./protocol.mjs";

function clean(fields) {
  return Object.fromEntries(Object.entries(fields).filter(([, value]) => value !== undefined));
}

function legacyIconToUnified(icon) {
  if (icon === undefined || icon === null) return undefined;
  if (typeof icon === "string") return icon;
  if (isPlainObject(icon) && typeof icon.image === "string") return { url: icon.image };
  return normalizeViewIcon(icon) ?? undefined;
}

function unifiedIconToLegacyCommand(icon) {
  if (icon === undefined || icon === null) return undefined;
  if (typeof icon === "string") return icon;
  if (isPlainObject(icon)) {
    if (typeof icon.name === "string") return icon.name;
    if (typeof icon.emoji === "string") return `emoji:${icon.emoji}`;
    if (typeof icon.url === "string") return { image: icon.url };
  }
  return undefined;
}

function unifiedToneToCommand(tone) {
  const norm = normalizeTone(tone, "neutral");
  if (norm === "neutral" || norm === "accent") return "default";
  return norm;
}

function legacyCommandActionToUnified(action) {
  let dispatch;
  if (typeof action.copy === "string") dispatch = { kind: "copy", text: action.copy };
  else if (typeof action.openUrl === "string") dispatch = { kind: "openUrl", url: action.openUrl };
  else dispatch = { kind: "callback", action: action.id };
  const destructive = action.style === "destructive" ? true : undefined;
  return clean({
    id: action.id,
    title: action.title,
    icon: legacyIconToUnified(action.icon),
    tone: destructive ? "danger" : undefined,
    primary: action.primary,
    destructive,
    shortcut: action.shortcut,
    confirm: action.confirm,
    dispatch,
  });
}

function unifiedActionToLegacyCommand(action, path, warnings) {
  const base = {
    id: action.id,
    title: action.title,
    icon: unifiedIconToLegacyCommand(action.icon),
    shortcut: action.shortcut,
    primary: action.primary,
    style: action.destructive || action.tone === "danger" ? "destructive" : undefined,
    confirm: action.confirm ? clean({ title: action.confirm.title, message: action.confirm.message }) : undefined,
  };
  if (action.dispatch.kind === "copy") return clean({ ...base, copy: action.dispatch.text });
  if (action.dispatch.kind === "openUrl") return clean({ ...base, openUrl: action.dispatch.url });
  if (action.dispatch.kind === "command" || action.dispatch.kind === "intent") {
    warnings.push({
      path,
      code: "action-dispatch-mapped",
      message: `legacy CommandView maps "${action.dispatch.kind}" action "${action.id}" through onAction callback`,
      surface: "command-palette",
    });
  }
  return clean(base);
}

function legacyMetadataToUnified(entries) {
  if (!Array.isArray(entries)) return undefined;
  return entries.map((entry) => {
    if (entry.separator) return { separator: true };
    return clean({
      label: entry.label,
      text: entry.text,
      icon: legacyIconToUnified(entry.icon),
      link: entry.link,
      tags: Array.isArray(entry.tags)
        ? entry.tags.map((tag) => clean({ text: tag.text, tone: tag.tone === undefined ? undefined : normalizeTone(tag.tone) }))
        : undefined,
    });
  });
}

function unifiedMetadataToLegacy(entries) {
  if (!Array.isArray(entries)) return undefined;
  return entries.map((entry) => {
    if (entry.separator) return { separator: true };
    return clean({
      label: entry.label,
      text: entry.text,
      icon: unifiedIconToLegacyCommand(entry.icon),
      link: entry.link,
      tags: Array.isArray(entry.tags)
        ? entry.tags.map((tag) => clean({ text: tag.text, tone: tag.tone === undefined ? undefined : unifiedToneToCommand(tag.tone) }))
        : undefined,
    });
  });
}

export function fromCommandView(legacyView, options = {}) {
  if (!isPlainObject(legacyView) || typeof legacyView.type !== "string") {
    throw new Error("fromCommandView requires a legacy CommandView object");
  }
  let block;
  if (legacyView.type === "list") {
    block = clean({
      type: "list",
      searchBar: legacyView.searchBar,
      isLoading: legacyView.isLoading,
      showDetail: legacyView.showDetail,
      emptyView: legacyView.emptyView ? clean({ ...legacyView.emptyView, icon: legacyIconToUnified(legacyView.emptyView.icon) }) : undefined,
      sections: (legacyView.sections ?? []).map((sec) =>
        clean({
          id: sec.id,
          title: sec.title,
          items: (sec.items ?? []).map((item) =>
            clean({
              id: item.id,
              title: item.title,
              subtitle: item.subtitle,
              icon: legacyIconToUnified(item.icon),
              keywords: item.keywords,
              accessories: Array.isArray(item.accessories)
                ? item.accessories.map((acc) =>
                    clean({
                      text: acc.text,
                      icon: legacyIconToUnified(acc.icon),
                      tooltip: acc.tooltip,
                      tone: acc.tone === undefined ? undefined : normalizeTone(acc.tone),
                    }),
                  )
                : undefined,
              detail: item.detail ? clean({ markdown: item.detail.markdown, metadata: legacyMetadataToUnified(item.detail.metadata) }) : undefined,
              actions: Array.isArray(item.actions) ? item.actions.map(legacyCommandActionToUnified) : undefined,
            }),
          ),
        }),
      ),
    });
  } else if (legacyView.type === "grid") {
    block = clean({
      type: "grid",
      searchBar: legacyView.searchBar,
      isLoading: legacyView.isLoading,
      columns: legacyView.columns,
      aspect: legacyView.aspect,
      emptyView: legacyView.emptyView ? clean({ ...legacyView.emptyView, icon: legacyIconToUnified(legacyView.emptyView.icon) }) : undefined,
      sections: (legacyView.sections ?? []).map((sec) =>
        clean({
          id: sec.id,
          title: sec.title,
          items: (sec.items ?? []).map((item) =>
            clean({
              id: item.id,
              title: item.title,
              subtitle: item.subtitle,
              content: isPlainObject(item.content) && "color" in item.content ? item.content : legacyIconToUnified(item.content),
              keywords: item.keywords,
              actions: Array.isArray(item.actions) ? item.actions.map(legacyCommandActionToUnified) : undefined,
            }),
          ),
        }),
      ),
    });
  } else if (legacyView.type === "detail") {
    block = clean({
      type: "detail",
      isLoading: legacyView.isLoading,
      markdown: legacyView.markdown ?? "",
      metadata: legacyMetadataToUnified(legacyView.metadata),
      actions: Array.isArray(legacyView.actions) ? legacyView.actions.map(legacyCommandActionToUnified) : undefined,
    });
  } else if (legacyView.type === "form") {
    block = clean({
      type: "form",
      isLoading: legacyView.isLoading,
      fields: legacyView.fields ?? [],
      values: legacyView.values,
      submitLabel: legacyView.submit?.title,
      submitAction: legacyView.submit?.action ?? "submit",
      actions: Array.isArray(legacyView.actions) ? legacyView.actions.map(legacyCommandActionToUnified) : undefined,
    });
  } else {
    throw new Error(`unsupported legacy CommandView type "${legacyView.type}"`);
  }
  return clean({
    protocol: VIEW_PROTOCOL_VERSION,
    id: options.id,
    title: legacyView.navigationTitle ?? options.title,
    block,
  });
}

export function toCommandView(viewDoc, options = {}) {
  const locale = options.locale ?? "zh-CN";
  const warnings = [];
  const block = viewDoc.block;
  const navigationTitle = viewDoc.title;
  if (block.type === "list") {
    const sections = Array.isArray(block.sections) ? block.sections : [{ items: Array.isArray(block.items) ? block.items : [] }];
    return {
      view: clean({
        type: "list",
        navigationTitle,
        searchBar: block.searchBar,
        isLoading: block.isLoading,
        showDetail: block.showDetail,
        emptyView: block.emptyView ? clean({ ...block.emptyView, icon: unifiedIconToLegacyCommand(block.emptyView.icon) }) : undefined,
        sections: sections.map((sec, s) =>
          clean({
            id: sec.id,
            title: sec.title,
            items: (sec.items ?? []).map((item, i) =>
              clean({
                id: item.id,
                title: item.title,
                subtitle: item.subtitle,
                icon: unifiedIconToLegacyCommand(item.icon),
                keywords: item.keywords,
                accessories: Array.isArray(item.accessories)
                  ? item.accessories.map((acc) =>
                      clean({
                        text: acc.text,
                        icon: unifiedIconToLegacyCommand(acc.icon),
                        tooltip: acc.tooltip,
                        tone: acc.tone === undefined ? undefined : unifiedToneToCommand(acc.tone),
                      }),
                    )
                  : undefined,
                detail: item.detail ? clean({ markdown: item.detail.markdown, metadata: unifiedMetadataToLegacy(item.detail.metadata) }) : undefined,
                actions: Array.isArray(item.actions)
                  ? item.actions.map((act, a) => unifiedActionToLegacyCommand(act, `block.sections[${s}].items[${i}].actions[${a}]`, warnings))
                  : undefined,
              }),
            ),
          }),
        ),
      }),
      warnings,
    };
  }
  if (block.type === "grid") {
    const sections = Array.isArray(block.sections) ? block.sections : [{ items: Array.isArray(block.items) ? block.items : [] }];
    return {
      view: clean({
        type: "grid",
        navigationTitle,
        searchBar: block.searchBar,
        isLoading: block.isLoading,
        columns: block.columns,
        aspect: block.aspect,
        emptyView: block.emptyView ? clean({ ...block.emptyView, icon: unifiedIconToLegacyCommand(block.emptyView.icon) }) : undefined,
        sections: sections.map((sec, s) =>
          clean({
            id: sec.id,
            title: sec.title,
            items: (sec.items ?? []).map((item, i) =>
              clean({
                id: item.id,
                title: item.title,
                subtitle: item.subtitle,
                content: isPlainObject(item.content) && "color" in item.content ? item.content : unifiedIconToLegacyCommand(item.content),
                keywords: item.keywords,
                actions: Array.isArray(item.actions)
                  ? item.actions.map((act, a) => unifiedActionToLegacyCommand(act, `block.sections[${s}].items[${i}].actions[${a}]`, warnings))
                  : undefined,
              }),
            ),
          }),
        ),
      }),
      warnings,
    };
  }
  if (block.type === "detail") {
    return {
      view: clean({
        type: "detail",
        navigationTitle,
        isLoading: block.isLoading,
        markdown: block.markdown,
        metadata: unifiedMetadataToLegacy(block.metadata),
        actions: Array.isArray(block.actions) ? block.actions.map((act, a) => unifiedActionToLegacyCommand(act, `block.actions[${a}]`, warnings)) : undefined,
      }),
      warnings,
    };
  }
  if (block.type === "form") {
    return {
      view: clean({
        type: "form",
        navigationTitle,
        isLoading: block.isLoading,
        fields: block.fields,
        values: block.values,
        submit: { title: block.submitLabel ?? "Submit", action: block.submitAction ?? "submit" },
        actions: Array.isArray(block.actions) ? block.actions.map((act, a) => unifiedActionToLegacyCommand(act, `block.actions[${a}]`, warnings)) : undefined,
      }),
      warnings,
    };
  }
  warnings.push({
    path: "block",
    code: "legacy-command-view-downgraded",
    message: `legacy CommandView has no native "${block.type}" primitive; converted for compatibility`,
    surface: "command-palette",
  });
  if (block.type === "metric") {
    const lines = [`# ${resolveViewText(block.value, locale)}`, resolveViewText(block.label, locale), resolveViewText(block.caption, locale)].filter(Boolean);
    return {
      view: clean({
        type: "detail",
        navigationTitle: navigationTitle ?? block.label,
        markdown: lines.join("\n\n"),
        actions: Array.isArray(block.actions) ? block.actions.map((act, a) => unifiedActionToLegacyCommand(act, `block.actions[${a}]`, warnings)) : undefined,
      }),
      warnings,
    };
  }
  if (block.type === "controls") {
    return {
      view: clean({
        type: "list",
        navigationTitle,
        sections: [
          {
            items: (block.items ?? []).map((item, i) =>
              clean({
                id: item.id,
                title: item.label,
                subtitle: item.kind === "toggle" ? String(item.value) : item.kind === "slider" ? `${item.value} (${item.min}..${item.max})` : undefined,
                actions: item.action ? [unifiedActionToLegacyCommand(item.action, `block.items[${i}].action`, warnings)] : undefined,
              }),
            ),
          },
        ],
      }),
      warnings,
    };
  }
  const firstChild = Array.isArray(block.children) && block.children.length > 0 ? block.children[0] : null;
  if (firstChild) {
    const converted = toCommandView({ ...viewDoc, block: firstChild }, options);
    return { view: converted.view, warnings: [...warnings, ...converted.warnings] };
  }
  return { view: clean({ type: "detail", navigationTitle, markdown: "" }), warnings };
}
