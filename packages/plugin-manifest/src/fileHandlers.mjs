export const MAX_FILE_HANDLERS = 8;
export const MAX_FILE_HANDLER_EXTENSIONS = 32;
export const MAX_HANDLED_FILES = 200;
export const FILE_HANDLER_SOURCES = ["drop", "open-with", "context-menu"];
export const FILE_HANDLER_ID = /^[a-z][a-z0-9-]{0,31}$/;
export const FILE_HANDLER_EXTENSION = /^[a-z0-9][a-z0-9_-]{0,15}$/;
export const DANGEROUS_FILE_EXTENSIONS = Object.freeze([
  "exe", "com", "scr", "pif", "bat", "cmd", "ps1", "psm1", "vbs", "vbe", "js", "jse", "wsf", "wsh", "hta", "cpl", "msi", "msp", "msc", "lnk", "url", "reg", "dll", "sys", "jar", "appx", "msix", "app", "command", "sh", "terminal", "workflow", "action", "pkg", "dmg",
]);

const isObject = (value) => value !== null && typeof value === "object" && !Array.isArray(value);

export function isDangerousExtension(extension) {
  return typeof extension === "string" && DANGEROUS_FILE_EXTENSIONS.includes(extension.toLowerCase().replace(/^\./, ""));
}

export function checkFileHandlers(value, path, check, commands) {
  if (value === undefined) return;
  if (!Array.isArray(value)) return check.error(path, "type", `${path} must be a list`);
  if (value.length > MAX_FILE_HANDLERS) check.error(path, "too-many", `${path}: at most ${MAX_FILE_HANDLERS} file handlers`);
  const ids = new Set();
  const commandIds = new Set(Array.isArray(commands) ? commands.filter(isObject).map((command) => command.id) : []);
  value.forEach((handler, index) => {
    const at = `${path}[${index}]`;
    if (!isObject(handler)) return check.error(at, "type", `${at} must be an object`);
    if (typeof handler.id !== "string" || !FILE_HANDLER_ID.test(handler.id)) check.error(`${at}.id`, "type", `${at}.id must be 1-32 lowercase letters, digits or -, starting with a letter`);
    else if (ids.has(handler.id)) check.error(`${at}.id`, "duplicate", `file handler id "${handler.id}" is used twice`);
    else ids.add(handler.id);
    check.localized(handler.title, `${at}.title`, true);
    if (typeof handler.command !== "string" || handler.command === "") check.error(`${at}.command`, "file-handler-command", `${at}.command must be the id of a command of this plugin`);
    else if (!commandIds.has(handler.command)) check.error(`${at}.command`, "file-handler-command", `${at}.command ${handler.command} is not in commands`);
    else if (Array.isArray(commands) && commands.find((command) => isObject(command) && command.id === handler.command)?.mode === "view") {
      check.error(`${at}.command`, "file-handler-command", `${at}.command ${handler.command} must be a command with mode "run"`);
    }
    const extensions = handler.extensions;
    if (!Array.isArray(extensions) || extensions.length === 0 || extensions.length > MAX_FILE_HANDLER_EXTENSIONS) {
      check.error(`${at}.extensions`, "file-handler-extension", `${at}.extensions must list 1-${MAX_FILE_HANDLER_EXTENSIONS} extensions such as "png", lowercase and without the dot`);
    } else {
      extensions.forEach((extension, position) => {
        const where = `${at}.extensions[${position}]`;
        if (typeof extension !== "string" || !FILE_HANDLER_EXTENSION.test(extension)) check.error(where, "file-handler-extension", `${where} must be a lowercase extension without the dot, such as "png"`);
        else if (isDangerousExtension(extension)) check.error(where, "file-handler-dangerous", `${where}: .${extension} files can run code, so a plugin cannot register for them`);
      });
      if (new Set(extensions).size !== extensions.length) check.warn(`${at}.extensions`, "duplicate", `${at}.extensions lists an extension more than once`);
    }
    if (handler.multiple !== undefined && typeof handler.multiple !== "boolean") check.error(`${at}.multiple`, "type", `${at}.multiple must be true or false`);
    check.unknown(handler, ["id", "title", "extensions", "command", "multiple"], `${at}.`);
  });
}

export function fileHandlersOf(app) {
  if (!isObject(app) || !Array.isArray(app.fileHandlers)) return [];
  return app.fileHandlers
    .filter((handler) => isObject(handler) && typeof handler.id === "string" && typeof handler.command === "string" && Array.isArray(handler.extensions))
    .map((handler) => ({
      id: handler.id,
      title: isObject(handler.title) ? { ...handler.title } : {},
      command: handler.command,
      extensions: handler.extensions.filter((extension) => typeof extension === "string" && FILE_HANDLER_EXTENSION.test(extension) && !isDangerousExtension(extension)),
      multiple: handler.multiple === true,
    }));
}
