import {
  VIEW_BLOCK_TYPES,
  VIEW_CONTROL_KINDS,
  VIEW_FORM_FIELD_TYPES,
  VIEW_GRID_ASPECTS,
  VIEW_GRID_COLUMNS,
  VIEW_LIMITS,
  VIEW_PROTOCOL_VERSION,
  VIEW_STACK_DIRECTIONS,
  VIEW_STACK_GAPS,
  VIEW_TREND_DIRECTIONS,
  isPlainObject,
} from "./protocol.mjs";
import {
  checkAction,
  checkActions,
  checkIcon,
  checkId,
  checkMetadata,
  checkSafety,
  checkSearchBar,
  checkStale,
  checkText,
  checkTone,
} from "./validate-fields.mjs";

function makeContext(options = {}) {
  const limits = { ...VIEW_LIMITS, ...(options.limits ?? {}) };
  const errors = [];
  const stats = { bytes: 0, nodes: 0, maxDepth: 0 };
  const addError = (path, code, message) => {
    errors.push({ path, code, message });
  };
  const countNode = (path) => {
    stats.nodes += 1;
    if (stats.nodes === limits.maxNodes + 1) {
      addError(path, "max-nodes", `view exceeds maximum node count of ${limits.maxNodes}`);
    }
    return stats.nodes <= limits.maxNodes;
  };
  return { limits, errors, stats, addError, countNode };
}

const ENCODER = new TextEncoder();

function measureBytes(value) {
  try {
    return ENCODER.encode(JSON.stringify(value) ?? "").byteLength;
  } catch {
    return -1;
  }
}

function checkListItem(item, path, ctx) {
  if (!ctx.countNode(path)) return;
  if (!isPlainObject(item)) {
    ctx.addError(path, "invalid-type", `${path} must be an object`);
    return;
  }
  checkId(item.id, `${path}.id`, ctx);
  checkText(item.title, `${path}.title`, ctx, { required: true, maxLength: ctx.limits.titleLength });
  checkText(item.subtitle, `${path}.subtitle`, ctx);
  checkIcon(item.icon, `${path}.icon`, ctx);
  if (item.accessories !== undefined) {
    if (!Array.isArray(item.accessories)) {
      ctx.addError(`${path}.accessories`, "invalid-type", `${path}.accessories must be an array`);
    } else {
      if (item.accessories.length > ctx.limits.accessories) {
        ctx.addError(`${path}.accessories`, "too-many", `${path}.accessories exceeds ${ctx.limits.accessories} accessories`);
      }
      for (let i = 0; i < item.accessories.length; i += 1) {
        const acc = item.accessories[i];
        if (!isPlainObject(acc)) {
          ctx.addError(`${path}.accessories[${i}]`, "invalid-type", `${path}.accessories[${i}] must be an object`);
          continue;
        }
        checkText(acc.text, `${path}.accessories[${i}].text`, ctx, { maxLength: ctx.limits.titleLength });
        checkIcon(acc.icon, `${path}.accessories[${i}].icon`, ctx);
        checkText(acc.tooltip, `${path}.accessories[${i}].tooltip`, ctx);
        checkTone(acc.tone, `${path}.accessories[${i}].tone`, ctx);
      }
    }
  }
  if (item.detail !== undefined) {
    if (!isPlainObject(item.detail)) {
      ctx.addError(`${path}.detail`, "invalid-type", `${path}.detail must be an object`);
    } else {
      if (item.detail.markdown !== undefined) {
        if (typeof item.detail.markdown !== "string") {
          ctx.addError(`${path}.detail.markdown`, "invalid-type", `${path}.detail.markdown must be a string`);
        } else if (item.detail.markdown.length > ctx.limits.markdown) {
          ctx.addError(`${path}.detail.markdown`, "too-long", `${path}.detail.markdown exceeds ${ctx.limits.markdown} characters`);
        }
      }
      checkMetadata(item.detail.metadata, `${path}.detail.metadata`, ctx);
    }
  }
  checkActions(item.actions, `${path}.actions`, ctx);
}

function checkGridItem(item, path, ctx) {
  if (!ctx.countNode(path)) return;
  if (!isPlainObject(item)) {
    ctx.addError(path, "invalid-type", `${path} must be an object`);
    return;
  }
  checkId(item.id, `${path}.id`, ctx);
  checkText(item.title, `${path}.title`, ctx, { maxLength: ctx.limits.titleLength });
  checkText(item.subtitle, `${path}.subtitle`, ctx);
  if (isPlainObject(item.content) && typeof item.content.color === "string" && item.content.color.trim().length > 0) {
    if (item.content.color.length > 64) {
      ctx.addError(`${path}.content.color`, "too-long", `${path}.content.color is too long`);
    }
  } else if (item.content === undefined) {
    ctx.addError(`${path}.content`, "required", `${path}.content is required`);
  } else {
    checkIcon(item.content, `${path}.content`, ctx);
  }
  checkActions(item.actions, `${path}.actions`, ctx);
}

function checkCollection(block, path, ctx, itemChecker) {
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

function checkMetric(block, path, ctx) {
  checkText(block.value, `${path}.value`, ctx, { required: true, maxLength: ctx.limits.titleLength });
  checkText(block.label, `${path}.label`, ctx, { required: true, maxLength: ctx.limits.titleLength });
  checkText(block.caption, `${path}.caption`, ctx);
  checkIcon(block.icon, `${path}.icon`, ctx);
  checkTone(block.tone, `${path}.tone`, ctx);
  checkStale(block.staleAfterMs, `${path}.staleAfterMs`, ctx);
  if (block.trend !== undefined) {
    if (!isPlainObject(block.trend) || !VIEW_TREND_DIRECTIONS.includes(block.trend.direction)) {
      ctx.addError(`${path}.trend`, "invalid-value", `${path}.trend.direction must be one of ${VIEW_TREND_DIRECTIONS.join(", ")}`);
    } else {
      checkText(block.trend.label, `${path}.trend.label`, ctx, { maxLength: ctx.limits.titleLength });
      checkTone(block.trend.tone, `${path}.trend.tone`, ctx);
    }
  }
  if (block.progress !== undefined) {
    if (typeof block.progress === "number") {
      if (!Number.isFinite(block.progress) || block.progress < 0 || block.progress > 1) {
        ctx.addError(`${path}.progress`, "invalid-number", `${path}.progress must be between 0 and 1`);
      }
    } else if (isPlainObject(block.progress)) {
      if (typeof block.progress.value !== "number" || !Number.isFinite(block.progress.value) || block.progress.value < 0) {
        ctx.addError(`${path}.progress.value`, "invalid-number", `${path}.progress.value must be a non-negative number`);
      }
      if (block.progress.max !== undefined && (typeof block.progress.max !== "number" || !Number.isFinite(block.progress.max) || block.progress.max <= 0)) {
        ctx.addError(`${path}.progress.max`, "invalid-number", `${path}.progress.max must be a positive number`);
      }
      if (block.progress.kind !== undefined && block.progress.kind !== "bar" && block.progress.kind !== "ring") {
        ctx.addError(`${path}.progress.kind`, "invalid-value", `${path}.progress.kind must be "bar" or "ring"`);
      }
    } else {
      ctx.addError(`${path}.progress`, "invalid-type", `${path}.progress must be a number or progress object`);
    }
  }
  checkActions(block.actions, `${path}.actions`, ctx);
}

function checkForm(block, path, ctx) {
  if (!Array.isArray(block.fields) || block.fields.length === 0) {
    ctx.addError(`${path}.fields`, "required", `${path}.fields must be a non-empty array`);
  } else {
    if (block.fields.length > ctx.limits.fields) {
      ctx.addError(`${path}.fields`, "too-many", `${path}.fields exceeds ${ctx.limits.fields} fields`);
    }
    for (let i = 0; i < block.fields.length; i += 1) {
      const field = block.fields[i];
      const fieldPath = `${path}.fields[${i}]`;
      if (!ctx.countNode(fieldPath)) break;
      if (!isPlainObject(field)) {
        ctx.addError(fieldPath, "invalid-type", `${fieldPath} must be an object`);
        continue;
      }
      checkId(field.id, `${fieldPath}.id`, ctx);
      if (!VIEW_FORM_FIELD_TYPES.includes(field.type)) {
        ctx.addError(`${fieldPath}.type`, "invalid-value", `${fieldPath}.type must be one of ${VIEW_FORM_FIELD_TYPES.join(", ")}`);
      }
      checkText(field.title, `${fieldPath}.title`, ctx, { required: true, maxLength: ctx.limits.titleLength });
      checkText(field.placeholder, `${fieldPath}.placeholder`, ctx, { maxLength: ctx.limits.titleLength });
      checkText(field.info, `${fieldPath}.info`, ctx);
      if (field.type === "select") {
        if (!Array.isArray(field.options) || field.options.length === 0) {
          ctx.addError(`${fieldPath}.options`, "required", `${fieldPath}.options must be a non-empty array for select fields`);
        } else {
          for (let j = 0; j < field.options.length; j += 1) {
            const opt = field.options[j];
            if (!isPlainObject(opt) || typeof opt.value !== "string") {
              ctx.addError(`${fieldPath}.options[${j}]`, "invalid-type", `${fieldPath}.options[${j}] must have string value and title`);
            } else {
              checkText(opt.title, `${fieldPath}.options[${j}].title`, ctx, { required: true, maxLength: ctx.limits.titleLength });
            }
          }
        }
      }
    }
  }
  checkText(block.submitLabel, `${path}.submitLabel`, ctx, { maxLength: ctx.limits.titleLength });
  checkActions(block.actions, `${path}.actions`, ctx);
}

function checkControls(block, path, ctx) {
  if (!Array.isArray(block.items) || block.items.length === 0) {
    ctx.addError(`${path}.items`, "required", `${path}.items must be a non-empty array`);
  } else {
    if (block.items.length > ctx.limits.controls) {
      ctx.addError(`${path}.items`, "too-many", `${path}.items exceeds ${ctx.limits.controls} controls`);
    }
    for (let i = 0; i < block.items.length; i += 1) {
      const item = block.items[i];
      const itemPath = `${path}.items[${i}]`;
      if (!ctx.countNode(itemPath)) break;
      if (!isPlainObject(item)) {
        ctx.addError(itemPath, "invalid-type", `${itemPath} must be an object`);
        continue;
      }
      if (!VIEW_CONTROL_KINDS.includes(item.kind)) {
        ctx.addError(`${itemPath}.kind`, "invalid-value", `${itemPath}.kind must be one of ${VIEW_CONTROL_KINDS.join(", ")}`);
        continue;
      }
      checkId(item.id, `${itemPath}.id`, ctx);
      checkText(item.label, `${itemPath}.label`, ctx, { required: true, maxLength: ctx.limits.titleLength });
      checkIcon(item.icon, `${itemPath}.icon`, ctx);
      checkTone(item.tone, `${itemPath}.tone`, ctx);
      if (item.kind === "toggle" && typeof item.value !== "boolean") {
        ctx.addError(`${itemPath}.value`, "invalid-type", `${itemPath}.value must be a boolean`);
      }
      if (item.kind === "slider") {
        const okNumbers = [item.value, item.min, item.max].every((n) => typeof n === "number" && Number.isFinite(n));
        if (!okNumbers || item.min >= item.max) {
          ctx.addError(itemPath, "invalid-number", `${itemPath} requires finite value, min and max with min < max`);
        }
        if (item.step !== undefined && (typeof item.step !== "number" || !Number.isFinite(item.step) || item.step <= 0)) {
          ctx.addError(`${itemPath}.step`, "invalid-number", `${itemPath}.step must be a positive number`);
        }
      }
      checkAction(item.action, `${itemPath}.action`, ctx);
    }
  }
  checkActions(block.actions, `${path}.actions`, ctx);
}

function checkBlock(block, path, depth, ctx) {
  if (depth > ctx.stats.maxDepth) ctx.stats.maxDepth = depth;
  if (depth > ctx.limits.maxDepth) {
    ctx.addError(path, "max-depth", `${path} exceeds maximum nesting depth of ${ctx.limits.maxDepth}`);
    return;
  }
  if (!ctx.countNode(path)) return;
  if (!isPlainObject(block)) {
    ctx.addError(path, "invalid-type", `${path} must be a block object`);
    return;
  }
  if (typeof block.type !== "string" || !VIEW_BLOCK_TYPES.includes(block.type)) {
    ctx.addError(`${path}.type`, "invalid-block", `${path}.type must be one of ${VIEW_BLOCK_TYPES.join(", ")}`);
    return;
  }
  if (block.type === "metric") return checkMetric(block, path, ctx);
  if (block.type === "list") {
    checkSearchBar(block.searchBar, `${path}.searchBar`, ctx);
    checkCollection(block, path, ctx, checkListItem);
    checkActions(block.actions, `${path}.actions`, ctx);
    return;
  }
  if (block.type === "grid") {
    checkSearchBar(block.searchBar, `${path}.searchBar`, ctx);
    if (block.columns !== undefined && !VIEW_GRID_COLUMNS.includes(block.columns)) {
      ctx.addError(`${path}.columns`, "invalid-value", `${path}.columns must be one of ${VIEW_GRID_COLUMNS.join(", ")}`);
    }
    if (block.aspect !== undefined && !VIEW_GRID_ASPECTS.includes(block.aspect)) {
      ctx.addError(`${path}.aspect`, "invalid-value", `${path}.aspect must be one of ${VIEW_GRID_ASPECTS.join(", ")}`);
    }
    checkCollection(block, path, ctx, checkGridItem);
    checkActions(block.actions, `${path}.actions`, ctx);
    return;
  }
  if (block.type === "detail") {
    if (typeof block.markdown !== "string") {
      ctx.addError(`${path}.markdown`, "required", `${path}.markdown must be a string`);
    } else if (block.markdown.length > ctx.limits.markdown) {
      ctx.addError(`${path}.markdown`, "too-long", `${path}.markdown exceeds ${ctx.limits.markdown} characters`);
    }
    checkMetadata(block.metadata, `${path}.metadata`, ctx);
    checkActions(block.actions, `${path}.actions`, ctx);
    return;
  }
  if (block.type === "form") return checkForm(block, path, ctx);
  if (block.type === "controls") return checkControls(block, path, ctx);
  if (!VIEW_STACK_DIRECTIONS.includes(block.direction)) {
    ctx.addError(`${path}.direction`, "invalid-value", `${path}.direction must be "vertical" or "horizontal"`);
  }
  if (block.gap !== undefined) {
    const validNumber = typeof block.gap === "number" && Number.isFinite(block.gap) && block.gap >= 0;
    const validToken = typeof block.gap === "string" && VIEW_STACK_GAPS.includes(block.gap);
    if (!validNumber && !validToken) {
      ctx.addError(`${path}.gap`, "invalid-value", `${path}.gap must be a non-negative number or one of ${VIEW_STACK_GAPS.join(", ")}`);
    }
  }
  if (!Array.isArray(block.children) || block.children.length === 0) {
    ctx.addError(`${path}.children`, "required", `${path}.children must be a non-empty array`);
    return;
  }
  for (let i = 0; i < block.children.length; i += 1) {
    checkBlock(block.children[i], `${path}.children[${i}]`, depth + 1, ctx);
  }
}

export function validateViewBlock(block, options = {}) {
  const ctx = makeContext(options);
  ctx.stats.bytes = measureBytes(block);
  if (ctx.stats.bytes < 0) {
    ctx.addError("block", "not-serializable", "view block must be JSON-serializable");
    return { ok: false, errors: ctx.errors, stats: ctx.stats };
  }
  if (ctx.stats.bytes > ctx.limits.bytes) {
    ctx.addError("block", "too-large", `view exceeds ${ctx.limits.bytes} bytes`);
  }
  checkBlock(block, "block", 1, ctx);
  return { ok: ctx.errors.length === 0, errors: ctx.errors, stats: ctx.stats };
}

export function validateViewDocument(doc, options = {}) {
  const ctx = makeContext(options);
  ctx.stats.bytes = measureBytes(doc);
  if (ctx.stats.bytes < 0) {
    ctx.addError("$", "not-serializable", "view document must be JSON-serializable");
    return { ok: false, errors: ctx.errors, stats: ctx.stats };
  }
  if (ctx.stats.bytes > ctx.limits.bytes) {
    ctx.addError("$", "too-large", `view document exceeds ${ctx.limits.bytes} bytes`);
  }
  if (!isPlainObject(doc)) {
    ctx.addError("$", "invalid-type", "view document must be an object");
    return { ok: false, errors: ctx.errors, stats: ctx.stats };
  }
  if (doc.protocol !== VIEW_PROTOCOL_VERSION) {
    ctx.addError("protocol", "invalid-protocol", `protocol must be "${VIEW_PROTOCOL_VERSION}"`);
  }
  if (doc.id !== undefined) checkId(doc.id, "id", ctx);
  checkText(doc.title, "title", ctx, { maxLength: ctx.limits.titleLength });
  checkText(doc.subtitle, "subtitle", ctx);
  checkStale(doc.staleAfterMs, "staleAfterMs", ctx);
  checkSafety(doc.safetyLevel, "safetyLevel", ctx);
  checkActions(doc.actions, "actions", ctx);
  checkMetadata(doc.metadata, "metadata", ctx);
  checkBlock(doc.block, "block", 1, ctx);
  return { ok: ctx.errors.length === 0, errors: ctx.errors, stats: ctx.stats };
}
