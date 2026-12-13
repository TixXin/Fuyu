import { isSemanticPayloadType } from "@fuyu/plugin-manifest";
import { VIEW_PROTOCOL_VERSION, validateViewDocument } from "@fuyu/plugin-view";
import {
  COMMAND_VIEW_LIMITS as LIMITS,
  COMMAND_VIEW_TYPES,
  VIEW_FORM_FIELD_TYPES,
  VIEW_GRID_ASPECTS,
  VIEW_GRID_COLUMNS,
  VIEW_TONES,
} from "../command-views.mjs";
import { serviceError } from "./services.mjs";

const LOCALES = new Set(["zh-CN", "en"]);
const STYLES = new Set(["default", "destructive"]);
const FILTERING = new Set(["host", "plugin"]);

const bad = (path, message) => {
  throw serviceError("bad-view", `${path} ${message}`, { path });
};

const isObject = (value) => value !== null && typeof value === "object" && !Array.isArray(value);
const isText = (value) =>
  typeof value === "string" || (isObject(value) && Object.entries(value).every(([key, item]) => LOCALES.has(key) && typeof item === "string"));

function text(value, path, required = false) {
  if (value === undefined && !required) return;
  if (!isText(value)) bad(path, 'must be a string or { "zh-CN", en }');
}

function string(value, path, required = false) {
  if (value === undefined && !required) return;
  if (typeof value !== "string" || (required && value === "")) bad(path, "must be a non-empty string");
}

function flag(value, path) {
  if (value !== undefined && typeof value !== "boolean") bad(path, "must be true or false");
}

function oneOf(value, allowed, path) {
  if (value !== undefined && !allowed.has(value)) bad(path, `must be one of ${[...allowed].join(", ")}`);
}

function icon(value, path, required = false) {
  if (value === undefined && !required) return;
  if (typeof value === "string" && value !== "") return;
  if (isObject(value) && typeof value.image === "string" && value.image !== "") return;
  bad(path, "must be an icon name or { image }");
}

function list(value, path, max, required = false) {
  if (value === undefined && !required) return [];
  if (!Array.isArray(value)) bad(path, "must be a list");
  if (value.length > max) bad(path, `has more than ${max} entries`);
  return value;
}

function object(value, path) {
  if (!isObject(value)) bad(path, "must be an object");
  return value;
}

function strings(value, path) {
  for (const [index, word] of list(value, path, LIMITS.items).entries()) string(word, `${path}[${index}]`);
}

const httpUrl = (value) => {
  try {
    const url = new URL(value);
    return url.protocol === "http:" || url.protocol === "https:";
  } catch {
    return false;
  }
};

function actions(value, path) {
  const seen = new Set();
  for (const [index, raw] of list(value, path, LIMITS.actions).entries()) {
    const at = `${path}[${index}]`;
    const action = object(raw, at);
    string(action.id, `${at}.id`, true);
    if (seen.has(action.id)) bad(`${at}.id`, `repeats ${action.id}`);
    seen.add(action.id);
    text(action.title, `${at}.title`, true);
    icon(action.icon, `${at}.icon`);
    string(action.shortcut, `${at}.shortcut`);
    flag(action.primary, `${at}.primary`);
    oneOf(action.style, STYLES, `${at}.style`);
    if (action.confirm !== undefined) {
      object(action.confirm, `${at}.confirm`);
      text(action.confirm.title, `${at}.confirm.title`, true);
      text(action.confirm.message, `${at}.confirm.message`);
    }
    if (action.copy !== undefined && typeof action.copy !== "string") bad(`${at}.copy`, "must be a string");
    if (action.openUrl !== undefined && (typeof action.openUrl !== "string" || !httpUrl(action.openUrl))) bad(`${at}.openUrl`, "must be an http or https link");
  }
}

function tone(value, path) {
  oneOf(value, new Set(VIEW_TONES), path);
}

function metadata(value, path) {
  for (const [index, raw] of list(value, path, LIMITS.metadata).entries()) {
    const at = `${path}[${index}]`;
    const entry = object(raw, at);
    if (entry.separator === true) continue;
    text(entry.label, `${at}.label`, true);
    text(entry.text, `${at}.text`);
    icon(entry.icon, `${at}.icon`);
    if (entry.link !== undefined) {
      object(entry.link, `${at}.link`);
      if (typeof entry.link.url !== "string" || !httpUrl(entry.link.url)) bad(`${at}.link.url`, "must be an http or https link");
      text(entry.link.text, `${at}.link.text`);
    }
    for (const [tagIndex, tag] of list(entry.tags, `${at}.tags`, LIMITS.actions).entries()) {
      object(tag, `${at}.tags[${tagIndex}]`);
      text(tag.text, `${at}.tags[${tagIndex}].text`, true);
      tone(tag.tone, `${at}.tags[${tagIndex}].tone`);
    }
  }
}

function markdown(value, path, required = false) {
  if (value === undefined && !required) return;
  if (typeof value !== "string") bad(path, "must be a string");
  if (value.length > LIMITS.markdown) bad(path, `is longer than ${LIMITS.markdown} characters`);
}

function payload(value, path, required = false) {
  if (value === undefined && !required) return null;
  const item = object(value, path);
  if (!isSemanticPayloadType(item.type)) bad(`${path}.type`, "must be a valid semantic payload type");
  if (item.text !== undefined && typeof item.text !== "string") bad(`${path}.text`, "must be a string");
  if (item.url !== undefined && (typeof item.url !== "string" || !httpUrl(item.url))) bad(`${path}.url`, "must be an http or https link");
  if (item.path !== undefined) string(item.path, `${path}.path`, true);
  if (item.paths !== undefined) {
    for (const [index, entry] of list(item.paths, `${path}.paths`, LIMITS.items, true).entries()) string(entry, `${path}.paths[${index}]`, true);
  }
  if (item.mime !== undefined) string(item.mime, `${path}.mime`, true);
  return item;
}

function listItem(item, at) {
  text(item.subtitle, `${at}.subtitle`);
  icon(item.icon, `${at}.icon`);
  text(item.title, `${at}.title`, true);
  for (const [index, raw] of list(item.accessories, `${at}.accessories`, LIMITS.accessories).entries()) {
    const accessory = object(raw, `${at}.accessories[${index}]`);
    text(accessory.text, `${at}.accessories[${index}].text`);
    icon(accessory.icon, `${at}.accessories[${index}].icon`);
    text(accessory.tooltip, `${at}.accessories[${index}].tooltip`);
    tone(accessory.tone, `${at}.accessories[${index}].tone`);
  }
  if (item.detail !== undefined) {
    object(item.detail, `${at}.detail`);
    markdown(item.detail.markdown, `${at}.detail.markdown`);
    metadata(item.detail.metadata, `${at}.detail.metadata`);
  }
  payload(item.payload, `${at}.payload`);
}

function gridItem(item, at) {
  text(item.title, `${at}.title`);
  text(item.subtitle, `${at}.subtitle`);
  payload(item.payload, `${at}.payload`);
  if (isObject(item.content) && typeof item.content.color === "string" && item.content.color !== "") return;
  icon(item.content, `${at}.content`, true);
}

function sections(value, path, check) {
  let count = 0;
  for (const [index, raw] of list(value, path, LIMITS.sections, true).entries()) {
    const at = `${path}[${index}]`;
    const section = object(raw, at);
    string(section.id, `${at}.id`);
    text(section.title, `${at}.title`);
    const items = list(section.items, `${at}.items`, LIMITS.items, true);
    count += items.length;
    if (count > LIMITS.items) bad(path, `have more than ${LIMITS.items} items in all`);
    const seen = new Set();
    for (const [itemIndex, rawItem] of items.entries()) {
      const itemAt = `${at}.items[${itemIndex}]`;
      const item = object(rawItem, itemAt);
      string(item.id, `${itemAt}.id`, true);
      if (seen.has(item.id)) bad(`${itemAt}.id`, `repeats ${item.id} in this section`);
      seen.add(item.id);
      strings(item.keywords, `${itemAt}.keywords`);
      actions(item.actions, `${itemAt}.actions`);
      check(item, itemAt);
    }
  }
}

function searchBar(value, path) {
  if (value === undefined) return;
  object(value, path);
  text(value.placeholder, `${path}.placeholder`);
  oneOf(value.filtering, FILTERING, `${path}.filtering`);
  flag(value.throttle, `${path}.throttle`);
}

function emptyView(value, path) {
  if (value === undefined) return;
  object(value, path);
  text(value.title, `${path}.title`, true);
  text(value.description, `${path}.description`);
  icon(value.icon, `${path}.icon`);
}

function form(view, path) {
  const ids = new Set();
  for (const [index, raw] of list(view.fields, `${path}.fields`, LIMITS.fields, true).entries()) {
    const at = `${path}.fields[${index}]`;
    const field = object(raw, at);
    string(field.id, `${at}.id`, true);
    if (ids.has(field.id)) bad(`${at}.id`, `repeats ${field.id}`);
    ids.add(field.id);
    oneOf(field.type, new Set(VIEW_FORM_FIELD_TYPES), `${at}.type`);
    if (field.type === undefined) bad(`${at}.type`, "is missing");
    text(field.title, `${at}.title`, true);
    text(field.placeholder, `${at}.placeholder`);
    text(field.info, `${at}.info`);
    flag(field.required, `${at}.required`);
    if (field.type === "select" || field.options !== undefined) {
      const options = list(field.options, `${at}.options`, LIMITS.items, field.type === "select");
      if (field.type === "select" && options.length === 0) bad(`${at}.options`, "needs at least one option");
      for (const [optionIndex, option] of options.entries()) {
        object(option, `${at}.options[${optionIndex}]`);
        string(option.value, `${at}.options[${optionIndex}].value`);
        if (typeof option.value !== "string") bad(`${at}.options[${optionIndex}].value`, "must be a string");
        text(option.title, `${at}.options[${optionIndex}].title`, true);
      }
    }
  }
  if (view.values !== undefined) object(view.values, `${path}.values`);
  object(view.submit, `${path}.submit`);
  text(view.submit.title, `${path}.submit.title`, true);
  string(view.submit.action, `${path}.submit.action`);
}

function byType(view, path) {
  if (view.type === "list") {
    searchBar(view.searchBar, `${path}.searchBar`);
    emptyView(view.emptyView, `${path}.emptyView`);
    flag(view.showDetail, `${path}.showDetail`);
    sections(view.sections, `${path}.sections`, listItem);
  } else if (view.type === "grid") {
    searchBar(view.searchBar, `${path}.searchBar`);
    emptyView(view.emptyView, `${path}.emptyView`);
    oneOf(view.columns, new Set(VIEW_GRID_COLUMNS), `${path}.columns`);
    oneOf(view.aspect, new Set(VIEW_GRID_ASPECTS), `${path}.aspect`);
    sections(view.sections, `${path}.sections`, gridItem);
  } else if (view.type === "detail") {
    markdown(view.markdown, `${path}.markdown`, true);
    metadata(view.metadata, `${path}.metadata`);
    actions(view.actions, `${path}.actions`);
    payload(view.payload, `${path}.payload`);
  } else {
    form(view, path);
    actions(view.actions, `${path}.actions`);
  }
}

function plain(value, path) {
  let json;
  try {
    json = JSON.stringify(value);
  } catch {
    bad(path, "is not plain JSON data");
  }
  if (json === undefined) bad(path, "is missing");
  if (Buffer.byteLength(json, "utf8") > LIMITS.bytes) bad(path, `is larger than ${LIMITS.bytes} bytes`);
  return JSON.parse(json);
}

export function isViewDocument(value) {
  return isObject(value) && value.protocol === VIEW_PROTOCOL_VERSION && isObject(value.block);
}

export function checkView(value, path = "view") {
  const view = object(plain(value, path), path);
  if (isViewDocument(view)) {
    const checked = validateViewDocument(view);
    if (!checked.ok) {
      const first = checked.errors[0];
      bad(first?.path ? `${path}.${first.path}` : path, first?.message ?? "is not a valid fuyu-view/v1 document");
    }
    return view;
  }
  if (!COMMAND_VIEW_TYPES.includes(view.type)) bad(`${path}.type`, `must be one of ${COMMAND_VIEW_TYPES.join(", ")}`);
  text(view.navigationTitle, `${path}.navigationTitle`);
  flag(view.isLoading, `${path}.isLoading`);
  byType(view, path);
  return view;
}

export function mergeViewPatch(current, patch) {
  if (isObject(patch.replace)) return patch.replace;
  if (isViewDocument(current)) {
    const { appendMarkdown, replace: _replace, block: blockPatch, ...topFields } = patch;
    let nextBlock = current.block;
    if (isObject(blockPatch)) {
      nextBlock = { ...current.block, ...blockPatch, type: current.block.type };
    }
    if (typeof appendMarkdown === "string" && nextBlock.type === "detail") {
      nextBlock = { ...nextBlock, markdown: `${nextBlock.markdown ?? ""}${appendMarkdown}` };
    }
    return { ...current, ...topFields, protocol: VIEW_PROTOCOL_VERSION, block: nextBlock };
  }
  const { appendMarkdown, replace: _replace, ...fields } = patch;
  const next = { ...current, ...fields, type: current.type };
  if (typeof appendMarkdown === "string" && current.type === "detail") next.markdown = `${next.markdown ?? ""}${appendMarkdown}`;
  return next;
}

export function checkPatch(current, value) {
  const patch = object(plain(value, "patch"), "patch");
  if (patch.replace !== undefined) {
    checkView(patch.replace, "patch.replace");
    return { patch, view: patch.replace };
  }
  if (isViewDocument(current)) {
    if (isObject(patch.block) && patch.block.type !== undefined && patch.block.type !== current.block.type) {
      bad("patch.block.type", `cannot turn a ${current.block.type} block into ${String(patch.block.type)}`);
    }
    if (patch.appendMarkdown !== undefined && (typeof patch.appendMarkdown !== "string" || current.block.type !== "detail")) {
      bad("patch.appendMarkdown", "must be a string, and only for a detail view");
    }
    return { patch, view: checkView(mergeViewPatch(current, patch), "patch") };
  }
  if (patch.type !== undefined && patch.type !== current.type) bad("patch.type", `cannot turn a ${current.type} view into ${String(patch.type)}`);
  if (patch.appendMarkdown !== undefined && (typeof patch.appendMarkdown !== "string" || current.type !== "detail")) {
    bad("patch.appendMarkdown", "must be a string, and only for a detail view");
  }
  return { patch, view: checkView(mergeViewPatch(current, patch), "patch") };
}

export function checkActionResult(value) {
  if (value === undefined || value === null) return {};
  const result = object(plain(value, "result"), "result");
  const clean = {};
  if (result.push !== undefined) {
    const push = object(result.push, "result.push");
    if (push.view !== undefined) clean.push = { view: checkView(push.view, "result.push.view") };
    else {
      string(push.plugin, "result.push.plugin", false);
      if (push.plugin !== undefined && push.plugin === "") bad("result.push.plugin", "must be a non-empty string");
      string(push.command, "result.push.command", true);
      clean.push = {
        ...(push.plugin === undefined ? {} : { plugin: push.plugin }),
        command: push.command,
        ...(push.args === undefined ? {} : { args: push.args }),
      };
    }
  }
  if (result.handoff !== undefined) {
    const handoff = object(result.handoff, "result.handoff");
    const cleanPayload = payload(handoff.payload, "result.handoff.payload", true);
    let target;
    if (handoff.target !== undefined) {
      const rawTarget = object(handoff.target, "result.handoff.target");
      string(rawTarget.plugin, "result.handoff.target.plugin", true);
      string(rawTarget.command, "result.handoff.target.command", true);
      target = { plugin: rawTarget.plugin, command: rawTarget.command };
    }
    clean.handoff = target ? { payload: cleanPayload, target } : { payload: cleanPayload };
  }
  if (result.pop !== undefined) {
    if (result.pop !== true && !(Number.isSafeInteger(result.pop) && result.pop > 0)) bad("result.pop", "must be true or a positive whole number");
    clean.pop = result.pop;
  }
  if (result.replace !== undefined) clean.replace = checkView(result.replace, "result.replace");
  if (result.copy !== undefined) {
    if (typeof result.copy !== "string") bad("result.copy", "must be a string");
    clean.copy = result.copy;
  }
  if (result.page !== undefined) {
    string(result.page, "result.page", true);
    clean.page = result.page;
  }
  if (result.message !== undefined) {
    text(result.message, "result.message");
    clean.message = result.message;
  }
  if (result.close !== undefined) {
    flag(result.close, "result.close");
    clean.close = result.close;
  }
  return clean;
}
