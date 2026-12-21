import {
  VIEW_PROTOCOL_VERSION,
  actionSafetyLevel,
  isPlainObject,
  normalizeTone,
  normalizeViewIcon,
  resolveViewText,
} from "./protocol.mjs";
import {
  MACOS_WIDGET_LIST_LIMITS,
  MACOS_WIDGET_SIZES,
  SURFACE_CAPABILITIES,
  VIEW_SURFACES,
  getSurfaceCapabilities,
  resolveMacosWidgetListLimit,
} from "./surfaces.mjs";

export {
  MACOS_WIDGET_LIST_LIMITS,
  MACOS_WIDGET_SIZES,
  SURFACE_CAPABILITIES,
  VIEW_SURFACES,
  getSurfaceCapabilities,
  resolveMacosWidgetListLimit,
};

function clean(fields) {
  return Object.fromEntries(Object.entries(fields).filter(([, value]) => value !== undefined));
}

function adaptIcon(icon, path, cap, warn) {
  if (icon === undefined || icon === null) return undefined;
  const normalized = normalizeViewIcon(icon);
  if (!normalized) return undefined;
  if (!cap.supportsRichIcons && "url" in normalized) {
    warn(path, "rich-icon-omitted", `${cap.id} does not render image URL icons; icon omitted`);
    return undefined;
  }
  return typeof icon === "string" ? icon : normalized;
}

function adaptAction(action, path, cap, warn) {
  if (!isPlainObject(action) || !isPlainObject(action.dispatch)) return null;
  if (!cap.dispatchKinds.includes(action.dispatch.kind)) {
    warn(path, "dispatch-unsupported", `${cap.id} does not support "${action.dispatch.kind}" actions; action "${action.id}" omitted`);
    return null;
  }
  const next = {
    ...action,
    tone: action.tone === undefined ? undefined : normalizeTone(action.tone),
    icon: adaptIcon(action.icon, `${path}.icon`, cap, warn),
  };
  if (next.shortcut !== undefined && !cap.supportsShortcut) {
    delete next.shortcut;
    warn(`${path}.shortcut`, "shortcut-omitted", `${cap.id} ignores keyboard shortcuts`);
  }
  if (next.confirm !== undefined && !cap.supportsConfirm) {
    delete next.confirm;
    warn(`${path}.confirm`, "confirm-omitted", `${cap.id} does not show confirmation dialogs`);
  }
  if (cap.supportsSafetyLevels) {
    next.safetyLevel = actionSafetyLevel(next);
  }
  return clean(next);
}

function adaptActions(actions, path, cap, warn) {
  if (!Array.isArray(actions) || actions.length === 0) return undefined;
  const adapted = [];
  for (let i = 0; i < actions.length; i += 1) {
    const item = adaptAction(actions[i], `${path}[${i}]`, cap, warn);
    if (item) adapted.push(item);
  }
  if (adapted.length <= cap.maxActionsPerItem) return adapted.length > 0 ? adapted : undefined;
  const primary = adapted.filter((item) => item.primary);
  const rest = adapted.filter((item) => !item.primary);
  const kept = [...primary, ...rest].slice(0, cap.maxActionsPerItem);
  warn(path, "actions-truncated", `${cap.id} keeps at most ${cap.maxActionsPerItem} action(s); dropped ${adapted.length - kept.length}`);
  return kept.length > 0 ? kept : undefined;
}

function firstLine(markdown) {
  const line = String(markdown ?? "")
    .split(/\r?\n/)
    .map((part) => part.replace(/^#+\s*/, "").trim())
    .find(Boolean);
  return line ? line.slice(0, 120) : "";
}

function summaryMetricForUnsupported(block, path, cap, opts, docTitle, warn) {
  const locale = opts.locale ?? "zh-CN";
  const label = docTitle ?? (block.type === "grid" ? "Grid" : block.type === "detail" ? "Detail" : block.type === "form" ? "Form" : "View");
  let value = block.type;
  let caption;
  if (block.type === "grid") {
    const count = Array.isArray(block.items)
      ? block.items.length
      : (block.sections ?? []).reduce((sum, sec) => sum + (Array.isArray(sec.items) ? sec.items.length : 0), 0);
    value = String(count);
    caption = locale.startsWith("zh") ? `共 ${count} 项，请在主面板查看完整网格` : `${count} items — open full panel to browse grid`;
  } else if (block.type === "detail") {
    const excerpt = firstLine(block.markdown);
    value = excerpt || (locale.startsWith("zh") ? "详情" : "Detail");
    caption = locale.startsWith("zh") ? "请在主面板查看完整 Markdown 内容" : "Open full panel to read full markdown detail";
  } else if (block.type === "form") {
    const count = Array.isArray(block.fields) ? block.fields.length : 0;
    value = resolveViewText(block.submitLabel, locale, locale.startsWith("zh") ? "填写表单" : "Open form");
    caption = locale.startsWith("zh") ? `${count} 个字段，请在主面板填写` : `${count} field(s) — open full panel to fill`;
  } else {
    value = locale.startsWith("zh") ? "摘要" : "Summary";
    caption = locale.startsWith("zh") ? "当前表面不支持交互控件，请在主面板操作" : "Open full panel for interactive controls";
  }
  warn(path, "block-downgraded", `${cap.id} does not support "${block.type}" blocks; downgraded to metric summary card`);
  const actions = adaptActions(block.actions ?? (opts.fallbackAction ? [opts.fallbackAction] : undefined), `${path}.actions`, cap, warn);
  return clean({ type: "metric", value, label, caption, tone: "neutral", actions });
}

function adaptListItem(item, path, cap, warn) {
  const next = {
    id: item.id,
    title: item.title,
    subtitle: item.subtitle,
    icon: adaptIcon(item.icon, `${path}.icon`, cap, warn),
    keywords: item.keywords,
    accessories: Array.isArray(item.accessories)
      ? item.accessories.map((acc, i) =>
          clean({
            ...acc,
            icon: adaptIcon(acc.icon, `${path}.accessories[${i}].icon`, cap, warn),
            tone: acc.tone === undefined ? undefined : normalizeTone(acc.tone),
          }),
        )
      : undefined,
    actions: adaptActions(item.actions, `${path}.actions`, cap, warn),
  };
  if (item.detail !== undefined) {
    if (cap.supportsDetailPane) next.detail = item.detail;
    else warn(`${path}.detail`, "detail-omitted", `${cap.id} does not render side detail panes; item detail omitted`);
  }
  return clean(next);
}

function adaptList(block, path, cap, warn) {
  const next = { type: "list", isLoading: block.isLoading, emptyView: block.emptyView };
  if (block.searchBar !== undefined) {
    if (cap.supportsSearchBar) next.searchBar = block.searchBar;
    else warn(`${path}.searchBar`, "search-bar-omitted", `${cap.id} does not render a search bar`);
  }
  if (block.showDetail !== undefined && cap.supportsDetailPane) next.showDetail = block.showDetail;
  if (Array.isArray(block.sections) && block.sections.length > 0) {
    if (cap.maxSections <= 1) {
      if (block.sections.length > 1) {
        warn(`${path}.sections`, "sections-flattened", `${cap.id} flattens ${block.sections.length} sections into a single list`);
      }
      const flat = block.sections.flatMap((sec, sIdx) =>
        (sec.items ?? []).map((item, iIdx) => adaptListItem(item, `${path}.sections[${sIdx}].items[${iIdx}]`, cap, warn)),
      );
      if (flat.length > cap.maxListItems) {
        warn(`${path}.items`, "items-truncated", `${cap.id} keeps at most ${cap.maxListItems} list items; dropped ${flat.length - cap.maxListItems}`);
      }
      next.items = flat.slice(0, cap.maxListItems);
    } else {
      let remaining = cap.maxListItems;
      let dropped = 0;
      const sections = [];
      const keptSections = block.sections.slice(0, cap.maxSections);
      if (block.sections.length > cap.maxSections) {
        warn(`${path}.sections`, "sections-truncated", `${cap.id} keeps at most ${cap.maxSections} sections`);
      }
      for (let s = 0; s < keptSections.length; s += 1) {
        const sec = keptSections[s];
        const items = [];
        for (let i = 0; i < (sec.items ?? []).length; i += 1) {
          if (remaining > 0) {
            items.push(adaptListItem(sec.items[i], `${path}.sections[${s}].items[${i}]`, cap, warn));
            remaining -= 1;
          } else {
            dropped += 1;
          }
        }
        sections.push(clean({ id: sec.id, title: sec.title, items }));
      }
      if (dropped > 0) {
        warn(`${path}.sections`, "items-truncated", `${cap.id} keeps at most ${cap.maxListItems} list items; dropped ${dropped}`);
      }
      next.sections = sections;
    }
  } else {
    const rawItems = Array.isArray(block.items) ? block.items : [];
    const adapted = rawItems.slice(0, cap.maxListItems).map((item, i) => adaptListItem(item, `${path}.items[${i}]`, cap, warn));
    if (rawItems.length > cap.maxListItems) {
      warn(`${path}.items`, "items-truncated", `${cap.id} keeps at most ${cap.maxListItems} list items; dropped ${rawItems.length - cap.maxListItems}`);
    }
    next.items = adapted;
  }
  next.actions = adaptActions(block.actions, `${path}.actions`, cap, warn);
  return clean(next);
}

function adaptControls(block, path, cap, opts, docTitle, warn) {
  const kept = [];
  for (let i = 0; i < (block.items ?? []).length; i += 1) {
    const item = block.items[i];
    const itemPath = `${path}.items[${i}]`;
    if (!cap.controlKinds.includes(item.kind)) {
      warn(itemPath, "control-kind-unsupported", `${cap.id} does not support "${item.kind}" controls; "${item.id}" omitted`);
      continue;
    }
    const action = adaptAction(item.action, `${itemPath}.action`, cap, warn);
    if (!action) continue;
    kept.push(
      clean({
        ...item,
        icon: adaptIcon(item.icon, `${itemPath}.icon`, cap, warn),
        tone: item.tone === undefined ? undefined : normalizeTone(item.tone),
        action,
      }),
    );
  }
  if (kept.length === 0) return summaryMetricForUnsupported(block, path, cap, opts, docTitle, warn);
  if (kept.length > cap.maxControls) {
    warn(`${path}.items`, "controls-truncated", `${cap.id} keeps at most ${cap.maxControls} controls; dropped ${kept.length - cap.maxControls}`);
  }
  return clean({
    type: "controls",
    items: kept.slice(0, cap.maxControls),
    actions: adaptActions(block.actions, `${path}.actions`, cap, warn),
  });
}

function adaptBlock(block, path, depth, cap, opts, docTitle, warn) {
  if (!isPlainObject(block)) return block;
  if (block.type === "stack") {
    const children = Array.isArray(block.children) ? block.children : [];
    if (!cap.blocks.includes("stack") || cap.maxStackDepth <= 0) {
      warn(
        path,
        "stack-flattened",
        children.length > 1
          ? `${cap.id} does not support stack layouts; kept first child and omitted ${children.length - 1} sibling block(s)`
          : `${cap.id} does not support stack layouts; unwrapped first child`,
      );
      return children.length > 0 ? adaptBlock(children[0], `${path}.children[0]`, depth, cap, opts, docTitle, warn) : summaryMetricForUnsupported(block, path, cap, opts, docTitle, warn);
    }
    if (depth >= cap.maxStackDepth) {
      warn(path, "stack-depth-clamped", `${cap.id} limits stack nesting to ${cap.maxStackDepth}; flattened deeper stack`);
      return children.length > 0 ? adaptBlock(children[0], `${path}.children[0]`, depth, cap, opts, docTitle, warn) : summaryMetricForUnsupported(block, path, cap, opts, docTitle, warn);
    }
    return clean({
      type: "stack",
      direction: block.direction,
      gap: block.gap,
      children: children.map((child, i) => adaptBlock(child, `${path}.children[${i}]`, depth + 1, cap, opts, docTitle, warn)),
    });
  }
  if (!cap.blocks.includes(block.type)) return summaryMetricForUnsupported(block, path, cap, opts, docTitle, warn);
  if (block.type === "metric") {
    const next = {
      ...block,
      icon: adaptIcon(block.icon, `${path}.icon`, cap, warn),
      tone: block.tone === undefined ? undefined : normalizeTone(block.tone),
      trend: block.trend ? clean({ ...block.trend, tone: block.trend.tone === undefined ? undefined : normalizeTone(block.trend.tone) }) : undefined,
      actions: adaptActions(block.actions, `${path}.actions`, cap, warn),
    };
    if (next.staleAfterMs !== undefined && !cap.supportsStaleAfterMs) {
      delete next.staleAfterMs;
      warn(`${path}.staleAfterMs`, "stale-after-omitted", `${cap.id} does not track staleAfterMs`);
    }
    return clean(next);
  }
  if (block.type === "list") return adaptList(block, path, cap, warn);
  if (block.type === "controls") return adaptControls(block, path, cap, opts, docTitle, warn);
  if (block.type === "grid") {
    const adaptGridItem = (item, itemPath) =>
      clean({
        ...item,
        content: isPlainObject(item.content) && "color" in item.content ? item.content : adaptIcon(item.content, `${itemPath}.content`, cap, warn) ?? item.content,
        actions: adaptActions(item.actions, `${itemPath}.actions`, cap, warn),
      });
    const next = {
      ...block,
      sections: Array.isArray(block.sections)
        ? block.sections.map((sec, s) => clean({ ...sec, items: (sec.items ?? []).map((item, i) => adaptGridItem(item, `${path}.sections[${s}].items[${i}]`)) }))
        : undefined,
      items: Array.isArray(block.items) ? block.items.map((item, i) => adaptGridItem(item, `${path}.items[${i}]`)) : undefined,
      actions: adaptActions(block.actions, `${path}.actions`, cap, warn),
    };
    if (next.searchBar !== undefined && !cap.supportsSearchBar) {
      delete next.searchBar;
      warn(`${path}.searchBar`, "search-bar-omitted", `${cap.id} does not render a search bar`);
    }
    return clean(next);
  }
  return clean({ ...block, actions: adaptActions(block.actions, `${path}.actions`, cap, warn) });
}

function collectSafetyLevel(doc) {
  const levels = [];
  const visitActions = (actions) => {
    for (const action of actions ?? []) levels.push(actionSafetyLevel(action));
  };
  const visitBlock = (block) => {
    if (!isPlainObject(block)) return;
    visitActions(block.actions);
    if (block.type === "list") {
      for (const item of block.items ?? []) visitActions(item.actions);
      for (const sec of block.sections ?? []) for (const item of sec.items ?? []) visitActions(item.actions);
    } else if (block.type === "controls") {
      for (const item of block.items ?? []) if (item.action) levels.push(actionSafetyLevel(item.action));
    } else if (block.type === "stack") {
      for (const child of block.children ?? []) visitBlock(child);
    }
  };
  visitActions(doc.actions);
  visitBlock(doc.block);
  if (levels.includes("control")) return "control";
  if (levels.includes("write")) return "write";
  return doc.safetyLevel ?? "read";
}

export function adaptViewForSurface(doc, surface, opts = {}) {
  const baseCap = getSurfaceCapabilities(surface);
  const cap =
    baseCap.id === "macos-widget" && opts.size !== undefined
      ? Object.freeze({ ...baseCap, maxListItems: resolveMacosWidgetListLimit(opts.size) })
      : baseCap;
  const warnings = [];
  const warn = (path, code, message) => {
    warnings.push({ path, code, message, surface: cap.id });
  };
  const adaptedBlock = adaptBlock(doc.block, "block", 1, cap, opts, doc.title, warn);
  const adaptedActions = adaptActions(doc.actions, "actions", cap, warn);
  let adaptedTimeline;
  if (doc.timeline !== undefined) {
    if (!cap.supportsTimeline) {
      warn("timeline", "timeline-omitted", `${cap.id} does not support timeline entries`);
    } else if (Array.isArray(doc.timeline)) {
      adaptedTimeline = doc.timeline.map((entry, idx) =>
        clean({
          at: entry.at,
          title: entry.title,
          subtitle: entry.subtitle,
          block: adaptBlock(entry.block, `timeline[${idx}].block`, 1, cap, opts, entry.title ?? doc.title, warn),
        }),
      );
    }
  }
  const nextDoc = {
    protocol: doc.protocol ?? VIEW_PROTOCOL_VERSION,
    id: doc.id,
    title: doc.title,
    subtitle: doc.subtitle,
    block: adaptedBlock,
    timeline: adaptedTimeline,
    actions: adaptedActions,
    metadata: cap.supportsMarkdown ? doc.metadata : undefined,
  };
  if (doc.staleAfterMs !== undefined) {
    if (cap.supportsStaleAfterMs) nextDoc.staleAfterMs = doc.staleAfterMs;
    else warn("staleAfterMs", "stale-after-omitted", `${cap.id} does not track staleAfterMs`);
  }
  if (cap.supportsSafetyLevels) nextDoc.safetyLevel = collectSafetyLevel(nextDoc);
  return { surface: cap.id, capabilities: cap, view: clean(nextDoc), warnings, downgraded: warnings.length > 0 };
}
