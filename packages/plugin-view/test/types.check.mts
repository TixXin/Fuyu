import {
  SURFACE_CAPABILITIES,
  VIEW_PROTOCOL_VERSION,
  VIEW_SURFACES,
  VIEW_TONES,
  adaptViewForSurface,
  controlsBlock,
  createViewDocument,
  fromCommandView,
  fromMobileCard,
  fromTrayCard,
  listBlock,
  metricBlock,
  normalizeTone,
  resolveViewText,
  stackBlock,
  toCommandView,
  toMobileCard,
  toTrayCard,
  validateViewDocument,
  viewAction,
  type SurfaceCapabilities,
  type ViewDocument,
  type ViewSurfaceId,
  type ViewTone,
} from "../src/index.mjs";

const tone: ViewTone = normalizeTone("default");
const surface: ViewSurfaceId = VIEW_SURFACES[0];
const cap: SurfaceCapabilities = SURFACE_CAPABILITIES[surface];

const doc: ViewDocument = createViewDocument(
  stackBlock({
    direction: "vertical",
    gap: "sm",
    children: [
      metricBlock({ value: "24°C", label: { "zh-CN": "天气", en: "Weather" }, tone }),
      listBlock({ items: [{ id: "1", title: "Row" }] }),
      controlsBlock({
        items: [
          {
            kind: "button",
            id: "go",
            label: "Go",
            action: viewAction({ id: "go", title: "Go", dispatch: { kind: "command", command: "demo.go" } }),
          },
        ],
      }),
    ],
  }),
  { id: "demo", title: { "zh-CN": "示例", en: "Demo" } },
);

const validation = validateViewDocument(doc);
const adapted = adaptViewForSurface(doc, "tray", { locale: "zh-CN" });
const text: string = resolveViewText(doc.title, "en");
const cmd = toCommandView(fromCommandView({ type: "detail", markdown: "# Hi" }));
const mob = toMobileCard(fromMobileCard({ kind: "status", value: "1" }), "en");
const tr = toTrayCard(fromTrayCard({ kind: "status", value: "1" }), "zh-CN");

export const typeCheckProbe = {
  version: VIEW_PROTOCOL_VERSION,
  tones: VIEW_TONES,
  cap,
  ok: validation.ok,
  downgraded: adapted.downgraded,
  text,
  cmd,
  mob,
  tr,
};
