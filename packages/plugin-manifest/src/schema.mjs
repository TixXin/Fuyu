import { ASSET_ID, MASCOT_KINDS, MAX_MASCOTS, MAX_SOUND_PACKS, MAX_THEMES, SOUND_EVENT_NAMES } from "./assets.mjs";
import { BINARY_TARGETS, MAX_BINARIES } from "./binaries.mjs";
import { MAX_CONTRIBUTE_POINTS, MAX_CONTRIBUTIONS_PER_POINT, MAX_EXTENSION_POINTS } from "./extensions.mjs";
import { FILE_HANDLER_EXTENSION, FILE_HANDLER_ID, MAX_FILE_HANDLER_EXTENSIONS, MAX_FILE_HANDLERS } from "./fileHandlers.mjs";
import { MAX_COMMAND_PAYLOAD_TYPES, SEMANTIC_PAYLOAD_PATTERN } from "./intents.mjs";
import { MAX_PLUGIN_NAME_LENGTH, SCOPED_PLUGIN_NAME, SERVICE_NAME } from "./names.mjs";
import { COMMAND_MENUS, DEFAULT_APP_KEY, DEFAULT_CATEGORIES, DESKTOP_WIDGET_SIZES, ISOLATION_MODES, MANIFEST_VERSION, MAX_COMMAND_WHEN_APPS, MAX_MOBILE_MEMBERS, MAX_MOBILE_SURFACES, MAX_SCREENSHOTS, MOBILE_LEVELS, PERMISSIONS, PLATFORMS, PLUGIN_KINDS, PLUGIN_SURFACES, REQUIRED_LOCALES } from "./manifest.mjs";
import { MAX_SLOT_POINT_PER_PLUGIN, MAX_SLOT_POINT_PROPS, MAX_SLOT_POINTS, SLOT_POINT_ACCEPTS, SLOT_POINT_KINDS, SLOT_POINT_SURFACES, SLOT_PROP_NAME } from "./slotPoints.mjs";

const text = { type: "string", minLength: 1 };
const list = (items = text) => ({ type: "array", items, uniqueItems: true });
const path = { type: "string", minLength: 1, pattern: "^(?![A-Za-z]:)(?!/)(?!.*\\\\)(?!(?:.*/)?\\.\\.?(?:/|$)).+$" };
const localized = {
  type: "object",
  required: REQUIRED_LOCALES,
  properties: Object.fromEntries(REQUIRED_LOCALES.map((locale) => [locale, text])),
  additionalProperties: { type: "string" },
};

export function manifestSchema({ appKey = DEFAULT_APP_KEY, categories = DEFAULT_CATEGORIES } = {}) {
  const app = {
    type: "object",
    required: ["manifest", "displayName", "description", "icon", "categories"],
    properties: {
      manifest: { const: MANIFEST_VERSION },
      kind: { enum: PLUGIN_KINDS, description: "Primary plugin surface: island, desktop-widget, or hybrid" },
      displayName: localized,
      description: localized,
      icon: { ...path, pattern: `${path.pattern.slice(0, -1)}\\.(?:png|svg)$` },
      categories: { ...list({ enum: categories }), minItems: 1 },
      screenshots: {
        type: "array",
        maxItems: MAX_SCREENSHOTS,
        items: { type: "object", required: ["path"], properties: { path, caption: localized } },
      },
      preview: { type: "boolean" },
      platforms: list({ enum: PLATFORMS }),
      surfaces: list({ enum: [...PLUGIN_SURFACES] }),
      host: path,
      isolation: { enum: ISOLATION_MODES, description: "Fault domain for third-party host code: worker (bounded worker pool, default) or process (dedicated Node subprocess)" },
      client: { type: "object", additionalProperties: path },
      inject: { type: "object", properties: { required: list(), optional: list() } },
      requires: { type: "object", propertyNames: { pattern: "^@[^/]+/[^/]+$" }, additionalProperties: text },
      enhances: { type: "object", propertyNames: { pattern: "^@[^/]+/[^/]+$" }, additionalProperties: text, description: "Optional foundation plugins this plugin enhances when installed and compatible" },
      provides: list(),
      replaces: list(),
      slots: list(),
      slotPoints: {
        type: "object",
        maxProperties: MAX_SLOT_POINTS,
        propertyNames: { pattern: SERVICE_NAME.source },
        description: "UI slot points this plugin opens for other plugins to contribute components or views to (<scope>.<slot>/v<N>)",
        additionalProperties: {
          type: "object",
          required: ["surface"],
          properties: {
            surface: { enum: [...SLOT_POINT_SURFACES], description: "Host window surface where this slot renders" },
            kind: { enum: [...SLOT_POINT_KINDS] },
            perPlugin: { type: "integer", minimum: 1, maximum: MAX_SLOT_POINT_PER_PLUGIN },
            max: { type: "integer", minimum: 1 },
            groupBy: { type: "string", pattern: SLOT_PROP_NAME.source },
            accepts: { ...list({ enum: [...SLOT_POINT_ACCEPTS] }), minItems: 1 },
            meta: { type: "object", description: "Lightweight JSON Schema subset validating contributor metadata" },
            props: { ...list({ type: "string", pattern: SLOT_PROP_NAME.source }), maxItems: MAX_SLOT_POINT_PROPS },
            permission: { anyOf: [{ type: "null" }, { enum: PERMISSIONS }] },
            description: { anyOf: [text, localized] },
          },
          additionalProperties: false,
        },
      },
      extensionPoints: {
        type: "object",
        maxProperties: MAX_EXTENSION_POINTS,
        propertyNames: { pattern: SERVICE_NAME.source },
        description: "Extension points this plugin opens for other plugins to contribute to (<scope>.<point>/v<N>)",
        additionalProperties: {
          type: "object",
          properties: {
            description: { anyOf: [text, localized] },
            multiple: { type: "boolean" },
            schema: { type: "object", description: "Lightweight JSON Schema subset validating contributed entries" },
          },
          additionalProperties: false,
        },
      },
      contributes: {
        type: "object",
        maxProperties: MAX_CONTRIBUTE_POINTS,
        propertyNames: { pattern: SERVICE_NAME.source },
        description: "Static JSON contributions to built-in or third-party extension points; contributors stay dormant until invoked",
        additionalProperties: {
          type: "array",
          minItems: 1,
          maxItems: MAX_CONTRIBUTIONS_PER_POINT,
        },
      },
      commands: {
        type: "array",
        items: {
          type: "object",
          required: ["id", "title"],
          properties: {
            id: text,
            title: localized,
            keybinding: text,
            menus: { ...list({ enum: COMMAND_MENUS }), description: "Menus that list this command: island is the island's right-click menu, tray is the tray card" },
            surfaces: { ...list({ enum: [...PLUGIN_SURFACES] }), description: "External surfaces (such as macos-widget) allowed to bind and trigger this command" },
            mode: { enum: ["run", "view"], description: "view: Enter in the quick panel opens the view the host code gives with ctx.commands.view instead of running the command" },
            fallback: { type: "boolean", description: "List this command at the bottom of the quick panel when nothing else matches, with what the user typed (at most 2 per plugin)" },
            keywords: { ...list({ type: "string", minLength: 1 }), maxItems: 16, description: "More words the quick panel matches this command by" },
            focusIsland: { type: "boolean", description: "Reveal and focus the island window when this command's global keybinding fires" },
            captureSelection: { type: "boolean", description: "Capture the foreground app's selected text when this command's global keybinding fires; requires selection:read in fuyu.permissions" },
            when: {
              type: "object",
              description: "Conditions under which this command's global keybinding fires",
              properties: {
                app: { ...list(text), minItems: 1, maxItems: MAX_COMMAND_WHEN_APPS, description: "Foreground application or process names (case-insensitive) where this keybinding is active" },
              },
              additionalProperties: false,
            },
            accepts: {
              ...list({ type: "string", pattern: SEMANTIC_PAYLOAD_PATTERN }),
              maxItems: MAX_COMMAND_PAYLOAD_TYPES,
              description: "Semantic payload types this command can consume via intents/v1 (text/plain, text/markdown, url, file, files, image, json, or json/<schema>)",
            },
            produces: {
              ...list({ type: "string", pattern: SEMANTIC_PAYLOAD_PATTERN }),
              maxItems: MAX_COMMAND_PAYLOAD_TYPES,
              description: "Semantic payload types this command produces when executed",
            },
          },
        },
      },
      network: list({ type: "string", pattern: "^(?:\\*\\.)?[a-z0-9.-]+$" }),
      permissions: list({ enum: PERMISSIONS }),
      config: path,
      desktopWidgets: {
        type: "object",
        properties: {
          defaultSize: { enum: DESKTOP_WIDGET_SIZES },
          resizable: { type: "boolean" },
          supportsFrameless: { type: "boolean" },
          lockChrome: { type: "boolean" },
          widgets: list({ type: "string", pattern: "^[A-Za-z0-9][A-Za-z0-9._:-]{0,63}$" }),
        },
      },
      mobile: {
        type: "object",
        required: ["surfaces"],
        description: "Panels this plugin may offer the paired phone, at most; the user still allows each level on the computer",
        properties: {
          surfaces: {
            type: "array",
            minItems: 1,
            maxItems: MAX_MOBILE_SURFACES,
            items: {
              type: "object",
              required: ["id", "level"],
              properties: {
                id: { type: "string", pattern: "^[a-z][a-z0-9-]{0,31}$" },
                level: { enum: MOBILE_LEVELS },
                view: { type: "string", minLength: 1, description: "A command of this plugin with mode view; its list view is shown on the phone as a list card" },
                staleAfterMs: { type: "integer", minimum: 10000, maximum: 86400000, description: "For view surfaces: when the phone greys the card out" },
                methods: { ...list({ type: "string", pattern: "^[A-Za-z][A-Za-z0-9]{0,31}$" }), minItems: 1, maxItems: MAX_MOBILE_MEMBERS },
                events: { ...list({ type: "string", pattern: "^[A-Za-z][A-Za-z0-9]{0,31}$" }), maxItems: MAX_MOBILE_MEMBERS },
              },
            },
          },
        },
      },
      fileHandlers: {
        type: "array",
        maxItems: MAX_FILE_HANDLERS,
        description: "Files this plugin can handle: dropped on the island, offered in the system Open with list and the Handle with Fuyu context-menu entry once the user turns on system integration",
        items: {
          type: "object",
          required: ["id", "title", "extensions", "command"],
          properties: {
            id: { type: "string", pattern: FILE_HANDLER_ID.source },
            title: localized,
            extensions: { ...list({ type: "string", pattern: FILE_HANDLER_EXTENSION.source }), minItems: 1, maxItems: MAX_FILE_HANDLER_EXTENSIONS, description: "Lowercase, without the dot; programs and scripts such as exe or bat are refused" },
            command: { ...text, description: "A command of this plugin with mode run; it gets args { files, source }" },
            multiple: { type: "boolean", description: "Accept several files in one call; otherwise the picker offers this handler for one file at a time" },
          },
        },
      },
      themes: {
        type: "array",
        maxItems: MAX_THEMES,
        description: "Declarative theme JSON presets (ThemeFile format); no host or client JavaScript required",
        items: {
          type: "object",
          required: ["id", "name", "file"],
          properties: {
            id: { type: "string", pattern: ASSET_ID.source },
            name: { anyOf: [text, localized] },
            description: { anyOf: [text, localized] },
            file: { ...path, pattern: `${path.pattern.slice(0, -1)}\\.json$` },
          },
          additionalProperties: false,
        },
      },
      mascots: {
        type: "array",
        maxItems: MAX_MASCOTS,
        description: "Declarative pixel or vector mascots; no host or client JavaScript required",
        items: {
          type: "object",
          required: ["id", "name", "kind", "file"],
          properties: {
            id: { type: "string", pattern: ASSET_ID.source },
            name: { anyOf: [text, localized] },
            kind: { enum: MASCOT_KINDS },
            file: { ...path, pattern: `${path.pattern.slice(0, -1)}\\.(?:json|svg)$` },
            sheet: { ...path, pattern: `${path.pattern.slice(0, -1)}\\.(?:webp|png)$` },
          },
          additionalProperties: false,
        },
      },
      soundPacks: {
        type: "array",
        maxItems: MAX_SOUND_PACKS,
        description: "Declarative sound packs mapping semantic sound events to package audio files; no host or client JavaScript required",
        items: {
          type: "object",
          required: ["id", "name", "dir", "events"],
          properties: {
            id: { type: "string", pattern: ASSET_ID.source },
            name: { anyOf: [text, localized] },
            description: { anyOf: [text, localized] },
            dir: path,
            events: {
              type: "object",
              minProperties: 1,
              propertyNames: { enum: SOUND_EVENT_NAMES },
              additionalProperties: { ...path, pattern: `${path.pattern.slice(0, -1)}\\.(?:wav|mp3|ogg|m4a)$` },
            },
          },
          additionalProperties: false,
        },
      },
      experimental: list(),
      binaries: {
        type: "object",
        maxProperties: MAX_BINARIES,
        propertyNames: { pattern: "^[a-z][a-z0-9-]{0,31}$", not: { const: "python" } },
        description: "Programs Fuyu downloads by sha256 from this plugin's own GitHub releases, for ctx.process.run",
        additionalProperties: {
          type: "object",
          required: ["source", "license", "targets"],
          properties: {
            source: { type: "string", pattern: "^https://github\\.com/[A-Za-z0-9-]+/[A-Za-z0-9._-]+/releases/download/[^/?#\\s]+/$" },
            license: text,
            targets: {
              type: "object",
              minProperties: 1,
              propertyNames: { enum: BINARY_TARGETS },
              additionalProperties: {
                type: "object",
                required: ["file", "sha256"],
                properties: { file: { type: "string", pattern: "^[A-Za-z0-9][A-Za-z0-9._+-]{0,199}$" }, sha256: { type: "string", pattern: "^[0-9a-f]{64}$" }, path },
              },
            },
          },
        },
      },
      runtimes: {
        type: "object",
        description: "Language runtimes Fuyu prepares for ctx.process.run; Python through uv",
        properties: { python: { type: "object", required: ["version"], properties: { version: { type: "string", pattern: "^(?:>=|==|~=)?3\\.\\d{1,2}(?:\\.\\d{1,3})?$" }, requirements: path } } },
        additionalProperties: false,
      },
      activation: { ...list({ type: "string", pattern: "^(?:startup|service:[a-z][a-z0-9-]*(?:\\.[a-z][a-z0-9-]*)*/v[1-9][0-9]{0,3}|command:[A-Za-z0-9][A-Za-z0-9._-]{0,127}|window:[a-z][a-z0-9-]{0,63}|schedule:[1-9][0-9]{0,3}[mh]|event:[a-z][a-z0-9-]*(?:\\.[a-z][a-z0-9-]*)*/v[1-9][0-9]{0,3}#[A-Za-z][A-Za-z0-9]{0,63}|uri:(?:\\*|[A-Za-z0-9][A-Za-z0-9._~/-]{0,575})|cron:[0-9*,/-]+(?: [0-9*,/-]+){4}|extends:[a-z][a-z0-9-]*(?:\\.[a-z][a-z0-9-]*)*/v[1-9][0-9]{0,3})$" }), minItems: 1, description: "When the host part starts; leave it out to start with the app" },
      idleUnload: { type: "string", pattern: "^[1-9][0-9]{0,3}[mh]$", description: "Unload the host part after this long without being used (5m to 24h); only for plugins with activation conditions" },
      nodeApis: { ...list(), description: "Written by the build: the Node modules the host part imports" },
      builtWith: { type: "string", description: "Written by the build: the SDK version" },
    },
  };
  return {
    $schema: "https://json-schema.org/draft/2020-12/schema",
    title: `${appKey} plugin package.json`,
    type: "object",
    required: ["name", "version", "type", "license", "repository", "engines", appKey],
    properties: {
      name: { type: "string", pattern: SCOPED_PLUGIN_NAME.source, maxLength: MAX_PLUGIN_NAME_LENGTH },
      version: { type: "string", pattern: "^(0|[1-9]\\d*)\\.(0|[1-9]\\d*)\\.(0|[1-9]\\d*)(?:-[0-9A-Za-z.-]+)?(?:\\+[0-9A-Za-z.-]+)?$" },
      type: { const: "module" },
      description: { type: "string" },
      license: { ...text, not: { const: "UNLICENSED" } },
      homepage: text,
      repository: { anyOf: [text, { type: "object", required: ["url"], properties: { url: text } }] },
      keywords: list(),
      files: list(),
      engines: { type: "object", required: [appKey], properties: { [appKey]: text } },
      [appKey]: app,
    },
  };
}
