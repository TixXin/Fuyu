import {
  VIEW_ACTION_DISPATCH_KINDS,
  VIEW_SAFETY_LEVELS,
  VIEW_TONES,
  isPlainObject,
  isSafeViewUrl,
} from "./protocol.mjs";

export function checkId(value, path, ctx) {
  if (typeof value !== "string" || value.trim().length === 0) {
    ctx.addError(path, "required", `${path} must be a non-empty string`);
    return;
  }
  if (value.length > ctx.limits.idLength) {
    ctx.addError(path, "too-long", `${path} exceeds ${ctx.limits.idLength} characters`);
  }
}

export function checkText(value, path, ctx, { required = false, maxLength = ctx.limits.textLength } = {}) {
  if (value === undefined || value === null) {
    if (required) ctx.addError(path, "required", `${path} is required`);
    return;
  }
  if (typeof value === "string") {
    if (required && value.trim().length === 0) {
      ctx.addError(path, "required", `${path} must not be empty`);
    } else if (value.length > maxLength) {
      ctx.addError(path, "too-long", `${path} exceeds ${maxLength} characters`);
    }
    return;
  }
  if (!isPlainObject(value)) {
    ctx.addError(path, "invalid-type", `${path} must be a string or locale map`);
    return;
  }
  let hasNonEmpty = false;
  for (const [locale, entry] of Object.entries(value)) {
    if (typeof entry !== "string") {
      ctx.addError(`${path}.${locale}`, "invalid-type", `${path}.${locale} must be a string`);
      continue;
    }
    if (entry.trim().length > 0) hasNonEmpty = true;
    if (entry.length > maxLength) {
      ctx.addError(`${path}.${locale}`, "too-long", `${path}.${locale} exceeds ${maxLength} characters`);
    }
  }
  if (required && !hasNonEmpty) {
    ctx.addError(path, "required", `${path} must include at least one non-empty localized string`);
  }
}

export function checkTone(value, path, ctx) {
  if (value === undefined) return;
  if (typeof value !== "string" || !VIEW_TONES.includes(value)) {
    ctx.addError(path, "invalid-tone", `${path} must be one of ${VIEW_TONES.join(", ")}`);
  }
}

export function checkIcon(value, path, ctx) {
  if (value === undefined) return;
  if (typeof value === "string") {
    if (value.trim().length === 0) {
      ctx.addError(path, "invalid-icon", `${path} must be a non-empty icon name`);
    } else if (value.length > ctx.limits.titleLength) {
      ctx.addError(path, "too-long", `${path} exceeds ${ctx.limits.titleLength} characters`);
    }
    return;
  }
  if (!isPlainObject(value)) {
    ctx.addError(path, "invalid-icon", `${path} must be a string or { name | url | emoji } object`);
    return;
  }
  const keys = ["name", "url", "emoji"].filter((key) => value[key] !== undefined);
  if (keys.length !== 1) {
    ctx.addError(path, "invalid-icon", `${path} must specify exactly one of name, url or emoji`);
    return;
  }
  const key = keys[0];
  if (typeof value[key] !== "string" || value[key].trim().length === 0) {
    ctx.addError(`${path}.${key}`, "invalid-icon", `${path}.${key} must be a non-empty string`);
    return;
  }
  if (key === "url" && !isSafeViewUrl(value.url, { allowDataImage: true, allowRelative: true })) {
    ctx.addError(`${path}.url`, "unsafe-url", `${path}.url must use http(s), safe data:image/* or a relative asset path`);
  }
}

export function checkStale(value, path, ctx) {
  if (value === undefined) return;
  if (typeof value !== "number" || !Number.isFinite(value) || value <= 0) {
    ctx.addError(path, "invalid-number", `${path} must be a positive finite number`);
  }
}

export function checkSafety(value, path, ctx) {
  if (value === undefined) return;
  if (typeof value !== "string" || !VIEW_SAFETY_LEVELS.includes(value)) {
    ctx.addError(path, "invalid-safety", `${path} must be one of ${VIEW_SAFETY_LEVELS.join(", ")}`);
  }
}

function checkDispatch(dispatch, path, ctx) {
  if (!isPlainObject(dispatch)) {
    ctx.addError(path, "required", `${path} must be an action dispatch object`);
    return;
  }
  if (typeof dispatch.kind !== "string" || !VIEW_ACTION_DISPATCH_KINDS.includes(dispatch.kind)) {
    ctx.addError(`${path}.kind`, "invalid-dispatch", `${path}.kind must be one of ${VIEW_ACTION_DISPATCH_KINDS.join(", ")}`);
    return;
  }
  if (dispatch.kind === "command") {
    checkId(dispatch.command, `${path}.command`, ctx);
  } else if (dispatch.kind === "callback") {
    checkId(dispatch.action, `${path}.action`, ctx);
  } else if (dispatch.kind === "copy") {
    if (typeof dispatch.text !== "string") {
      ctx.addError(`${path}.text`, "invalid-type", `${path}.text must be a string`);
    } else if (dispatch.text.length > ctx.limits.markdown) {
      ctx.addError(`${path}.text`, "too-long", `${path}.text exceeds ${ctx.limits.markdown} characters`);
    }
  } else if (dispatch.kind === "openUrl") {
    if (!isSafeViewUrl(dispatch.url)) {
      ctx.addError(`${path}.url`, "unsafe-url", `${path}.url must be a valid http: or https: URL`);
    }
  } else if (dispatch.kind === "intent") {
    if (typeof dispatch.payloadType !== "string" || dispatch.payloadType.trim().length === 0) {
      ctx.addError(`${path}.payloadType`, "required", `${path}.payloadType must be a non-empty string`);
    }
    if (dispatch.data === undefined) {
      ctx.addError(`${path}.data`, "required", `${path}.data is required for intent actions`);
    }
  }
}

export function checkAction(action, path, ctx) {
  if (!ctx.countNode(path)) return;
  if (!isPlainObject(action)) {
    ctx.addError(path, "invalid-type", `${path} must be an action object`);
    return;
  }
  checkId(action.id, `${path}.id`, ctx);
  checkText(action.title, `${path}.title`, ctx, { required: true, maxLength: ctx.limits.titleLength });
  checkIcon(action.icon, `${path}.icon`, ctx);
  checkTone(action.tone, `${path}.tone`, ctx);
  checkSafety(action.safetyLevel, `${path}.safetyLevel`, ctx);
  if (action.shortcut !== undefined && (typeof action.shortcut !== "string" || action.shortcut.trim().length === 0)) {
    ctx.addError(`${path}.shortcut`, "invalid-type", `${path}.shortcut must be a non-empty string`);
  }
  if (action.confirm !== undefined) {
    if (!isPlainObject(action.confirm)) {
      ctx.addError(`${path}.confirm`, "invalid-type", `${path}.confirm must be an object`);
    } else {
      checkText(action.confirm.title, `${path}.confirm.title`, ctx, { required: true, maxLength: ctx.limits.titleLength });
      checkText(action.confirm.message, `${path}.confirm.message`, ctx);
      checkText(action.confirm.confirmLabel, `${path}.confirm.confirmLabel`, ctx, { maxLength: ctx.limits.titleLength });
    }
  }
  checkDispatch(action.dispatch, `${path}.dispatch`, ctx);
}

export function checkActions(actions, path, ctx) {
  if (actions === undefined) return;
  if (!Array.isArray(actions)) {
    ctx.addError(path, "invalid-type", `${path} must be an array`);
    return;
  }
  if (actions.length > ctx.limits.actions) {
    ctx.addError(path, "too-many", `${path} exceeds ${ctx.limits.actions} actions`);
  }
  for (let i = 0; i < actions.length; i += 1) {
    checkAction(actions[i], `${path}[${i}]`, ctx);
  }
}

export function checkMetadata(metadata, path, ctx) {
  if (metadata === undefined) return;
  if (!Array.isArray(metadata)) {
    ctx.addError(path, "invalid-type", `${path} must be an array`);
    return;
  }
  if (metadata.length > ctx.limits.metadata) {
    ctx.addError(path, "too-many", `${path} exceeds ${ctx.limits.metadata} metadata entries`);
  }
  for (let i = 0; i < metadata.length; i += 1) {
    const entry = metadata[i];
    const entryPath = `${path}[${i}]`;
    if (!isPlainObject(entry)) {
      ctx.addError(entryPath, "invalid-type", `${entryPath} must be an object`);
      continue;
    }
    if (entry.separator === true) continue;
    checkText(entry.label, `${entryPath}.label`, ctx, { required: true, maxLength: ctx.limits.titleLength });
    checkText(entry.text, `${entryPath}.text`, ctx);
    checkIcon(entry.icon, `${entryPath}.icon`, ctx);
    if (entry.link !== undefined) {
      if (!isPlainObject(entry.link) || !isSafeViewUrl(entry.link.url)) {
        ctx.addError(`${entryPath}.link.url`, "unsafe-url", `${entryPath}.link.url must be a valid http: or https: URL`);
      } else {
        checkText(entry.link.text, `${entryPath}.link.text`, ctx, { maxLength: ctx.limits.titleLength });
      }
    }
    if (entry.tags !== undefined) {
      if (!Array.isArray(entry.tags)) {
        ctx.addError(`${entryPath}.tags`, "invalid-type", `${entryPath}.tags must be an array`);
      } else {
        for (let j = 0; j < entry.tags.length; j += 1) {
          const tag = entry.tags[j];
          if (!isPlainObject(tag)) {
            ctx.addError(`${entryPath}.tags[${j}]`, "invalid-type", `${entryPath}.tags[${j}] must be an object`);
            continue;
          }
          checkText(tag.text, `${entryPath}.tags[${j}].text`, ctx, { required: true, maxLength: ctx.limits.titleLength });
          checkTone(tag.tone, `${entryPath}.tags[${j}].tone`, ctx);
        }
      }
    }
  }
}

export function checkSearchBar(searchBar, path, ctx) {
  if (searchBar === undefined) return;
  if (!isPlainObject(searchBar)) {
    ctx.addError(path, "invalid-type", `${path} must be an object`);
    return;
  }
  checkText(searchBar.placeholder, `${path}.placeholder`, ctx, { maxLength: ctx.limits.titleLength });
  if (searchBar.filtering !== undefined && searchBar.filtering !== "host" && searchBar.filtering !== "plugin") {
    ctx.addError(`${path}.filtering`, "invalid-value", `${path}.filtering must be "host" or "plugin"`);
  }
}

export function checkCollection(block, path, ctx, itemChecker) {
  const hasSections = block.sections !== undefined;
  const hasItems = block.items !== undefined;
  if (!hasSections && !hasItems) {
    ctx.addError(path, "required", `${path} must provide either sections or items`);
    return;
  }
  let totalItems = 0;
  if (hasSections) {
    if (!Array.isArray(block.sections)) {
      ctx.addError(`${path}.sections`, "invalid-type", `${path}.sections must be an array`);
    } else {
      if (block.sections.length > ctx.limits.sections) {
        ctx.addError(`${path}.sections`, "too-many", `${path}.sections exceeds ${ctx.limits.sections} sections`);
      }
      for (let s = 0; s < block.sections.length; s += 1) {
        const sec = block.sections[s];
        const secPath = `${path}.sections[${s}]`;
        if (!isPlainObject(sec) || !Array.isArray(sec.items)) {
          ctx.addError(secPath, "invalid-type", `${secPath} must be a section object with an items array`);
          continue;
        }
        checkText(sec.title, `${secPath}.title`, ctx, { maxLength: ctx.limits.titleLength });
        for (let i = 0; i < sec.items.length; i += 1) {
          totalItems += 1;
          itemChecker(sec.items[i], `${secPath}.items[${i}]`, ctx);
        }
      }
    }
  }
  if (hasItems) {
    if (!Array.isArray(block.items)) {
      ctx.addError(`${path}.items`, "invalid-type", `${path}.items must be an array`);
    } else {
      for (let i = 0; i < block.items.length; i += 1) {
        totalItems += 1;
        itemChecker(block.items[i], `${path}.items[${i}]`, ctx);
      }
    }
  }
  if (totalItems > ctx.limits.items) {
    ctx.addError(path, "too-many", `${path} exceeds ${ctx.limits.items} total items`);
  }
}

function isValidTimelineTimestamp(value) {
  if (typeof value === "number") return Number.isFinite(value) && value > 0;
  if (typeof value === "string") {
    const trimmed = value.trim();
    if (!trimmed || trimmed.length > 64) return false;
    return Number.isFinite(Date.parse(trimmed));
  }
  return false;
}

export function checkTimeline(timeline, path, ctx, checkBlockFn) {
  if (timeline === undefined) return;
  if (!Array.isArray(timeline)) {
    ctx.addError(path, "invalid-type", `${path} must be an array`);
    return;
  }
  if (timeline.length > ctx.limits.timelineEntries) {
    ctx.addError(path, "too-many", `${path} exceeds ${ctx.limits.timelineEntries} timeline entries`);
  }
  for (let i = 0; i < timeline.length; i += 1) {
    const entry = timeline[i];
    const entryPath = `${path}[${i}]`;
    if (!ctx.countNode(entryPath)) break;
    if (!isPlainObject(entry)) {
      ctx.addError(entryPath, "invalid-type", `${entryPath} must be an object`);
      continue;
    }
    if (!isValidTimelineTimestamp(entry.at)) {
      ctx.addError(`${entryPath}.at`, "invalid-timestamp", `${entryPath}.at must be an ISO-8601 timestamp string or positive epoch milliseconds`);
    }
    checkText(entry.title, `${entryPath}.title`, ctx, { maxLength: ctx.limits.titleLength });
    checkText(entry.subtitle, `${entryPath}.subtitle`, ctx);
    checkBlockFn(entry.block, `${entryPath}.block`, 1, ctx);
  }
}
