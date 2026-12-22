import { act, type CSSProperties } from "react";
import { createRoot } from "react-dom/client";
import "../../../src/desktop/ui/styles/tokens.css";
import "../../../src/desktop/ui/features/plugin-kernel/PluginSlot.css";
import "../../../packages/plugin-base/src/client/ui.css";
import { Surface } from "../../../packages/plugin-base/src/client/ui.mjs";
import type { SurfaceVariant } from "../../../packages/plugin-base/src/client/ui.mjs";
import { backdrop, contrast, over, rgba } from "./uiContrast";

Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true });

const TONES = ["dark", "light"] as const;
const SCENES = ["wallpaper", "plain", "on-white", "on-black"] as const;
const PRESETS: [SurfaceVariant, string, string][] = [
  ["card", "普通卡片", "不透明，放在哪里都看得清"],
  ["frosted", "磨砂玻璃", "透一点，模糊得多"],
  ["glass", "液态玻璃", "透得多，上沿有高光"],
  ["outline", "描边", "只有一圈边，字直接落在后面"],
];
const FILLED = PRESETS.filter(([variant]) => variant !== "outline");
const BLURRED = ["frosted", "glass"];
const INKS: [string, string, number][] = [
  ["正文", "text", 4.5],
  ["次要", "text-secondary", 3],
  ["更淡", "text-muted", 3],
  ["强调", "accent", 3],
  ["信息", "info", 3],
  ["成功", "success", 3],
  ["警告", "warning", 3],
  ["危险", "danger", 3],
];
const CUSTOM = {
  "--fuyu-surface-background": "light-dark(rgb(255, 240, 210), rgb(10, 20, 30))",
  "--fuyu-surface-border": "rgb(200, 0, 0)",
  "--fuyu-surface-radius": "3px",
  "--fuyu-surface-shadow": "none",
  "--fuyu-surface-padding": "5px",
};

type Tone = (typeof TONES)[number];
const refs: Partial<Record<Tone, HTMLDivElement | null>> = {};

function Scene({ tone, scene }: { tone: Tone; scene: (typeof SCENES)[number] }) {
  const shown = scene === "wallpaper" || scene === "plain" ? PRESETS : FILLED;
  return (
    <div className={`scene ${scene}${tone === "light" ? " island-light" : ""}`} data-tone={tone} data-scene={scene}>
      <div className="plugin-slot">
        <div className="grid">
          {shown.map(([variant, title, note]) => (
            <Surface key={variant} variant={variant} className={`sample-${variant}`}>
              <div className="sample__title">{title}</div>
              <div className="sample__note">{note}</div>
            </Surface>
          ))}
        </div>
      </div>
    </div>
  );
}

function Overrides({ tone }: { tone: Tone }) {
  return (
    <div className={`scene plain${tone === "light" ? " island-light" : ""}`} data-tone={tone} data-scene="overrides">
      <div className="plugin-slot">
        <div className="grid">
          {PRESETS.map(([variant, title]) => <Surface key={variant} variant={variant} style={CUSTOM} className="own">{title}</Surface>)}
          <div style={CUSTOM as CSSProperties}><Surface className="own">写在外层</Surface></div>
          <Surface variant="glass" ariaLabel="今天的天气" className="outer">
            外层
            <Surface variant="glass" className="inner">里层</Surface>
          </Surface>
          <Surface style={CUSTOM} className="opened">
            开放的插槽
            <div className="plugin-slot"><Surface className="guest">别的插件</Surface></div>
          </Surface>
          <Surface id={`drag-${tone}`} ref={(node) => { refs[tone] = node; }} data-fuyu-drag-handle="" aria-labelledby={`drag-title-${tone}`} aria-live="polite" className="handle">
            <span id={`drag-title-${tone}`}>按住能拖</span>
          </Surface>
        </div>
      </div>
    </div>
  );
}

const stage = document.getElementById("stage")!;
const results = document.getElementById("results")!;
const messages: string[] = [];
const check = (ok: unknown, message: string) => {
  if (!ok) throw new Error(message);
  messages.push(`PASS ${message}`);
};
const find = (tone: Tone, scene: string, selector: string) => document.querySelector<HTMLElement>(`[data-tone=${tone}][data-scene=${scene}] ${selector}`)!;
const styleOf = (tone: Tone, scene: string, variant: string) => getComputedStyle(find(tone, scene, `.fuyu-ui-surface--${variant}`));
const opacity = (style: CSSStyleDeclaration) => rgba(style.backgroundColor)[3];

function readable(tone: Tone, scenes: readonly string[], variants: string[]) {
  const measured = scenes.flatMap((scene) => variants.flatMap((variant) => {
    const element = find(tone, scene, `.sample-${variant}`);
    const style = getComputedStyle(element);
    const fill = backdrop(element);
    const lit = [...style.backgroundImage.matchAll(/(?:rgba?|color)\([^()]*\)/g)].map(([color]) => over(rgba(color), fill));
    return INKS.map(([label, token, min]): [string, number, number] => {
      const ink = style.getPropertyValue(`--fuyu-plugin-${token}`).trim();
      if (!ink) throw new Error(`没有 --fuyu-plugin-${token}`);
      return [`${scene} ${variant} ${label}`, Math.min(...[fill, ...lit].map((under) => contrast(ink, under))), min];
    });
  }));
  const faint = measured.filter(([, ratio, min]) => ratio < min);
  const tightest = INKS.map(([label]) => measured.filter(([name]) => name.endsWith(label)).reduce((low, item) => (item[1] < low[1] ? item : low)));
  return { ok: faint.length === 0, text: (faint.length ? faint : tightest).map(([label, ratio]) => `${label} ${ratio.toFixed(2)}`).join("、") };
}

function groupRules(rules: CSSRuleList): { parent: CSSRuleList; owner: CSSStyleSheet | CSSGroupingRule; rule: CSSRule }[] {
  const owner = (rules[0]?.parentRule ?? rules[0]?.parentStyleSheet) as CSSStyleSheet | CSSGroupingRule;
  return [...rules].flatMap((rule) => [
    { parent: rules, owner, rule },
    ...(rule instanceof CSSGroupingRule ? groupRules(rule.cssRules) : []),
  ]);
}
const surfaceRules = () => [...document.styleSheets].flatMap((sheet) => groupRules(sheet.cssRules)).filter(({ rule }) => rule.cssText.includes(".fuyu-ui-surface"));

function withMedia(feature: string, run: () => void) {
  const media = surfaceRules().map(({ rule }) => rule).filter((rule): rule is CSSMediaRule => rule instanceof CSSMediaRule && rule.media.mediaText.includes(feature));
  if (media.length === 0) throw new Error(`没有 ${feature} 的样式`);
  const before = media.map((rule) => rule.media.mediaText);
  for (const rule of media) rule.media.mediaText = "all";
  run();
  media.forEach((rule, at) => (rule.media.mediaText = before[at]));
}

function withoutBlur(run: () => void) {
  const found = surfaceRules().filter(({ rule }) => rule instanceof CSSSupportsRule);
  if (found.length !== 1) throw new Error(`背景模糊的样式应当只有一段，找到 ${found.length} 段`);
  const [{ parent, owner, rule }] = found;
  const at = [...parent].indexOf(rule);
  const text = rule.cssText;
  owner.deleteRule(at);
  run();
  owner.insertRule(text, at);
}

async function run() {
  await act(async () => createRoot(stage).render(<>{TONES.map((tone) => <div key={tone} className="column" style={{ display: "grid", gap: 16, alignContent: "start" }}>{SCENES.map((scene) => <Scene key={scene} tone={tone} scene={scene} />)}<Overrides tone={tone} /></div>)}</>));

  for (const tone of TONES) {
    const worst = readable(tone, ["on-white", "on-black"], FILLED.map(([variant]) => variant));
    check(worst.ok, `${tone}：后面全白或全黑、一点没模糊时，三种有底的预设正文、次要文字和状态色连高光处都看得清，最低：${worst.text}`);
    const outline = readable(tone, ["plain"], ["outline"]);
    check(outline.ok && opacity(styleOf(tone, "plain", "outline")) === 0, `${tone}：描边不填底，字在岛的底色上看得清：${outline.text}`);
    const seen = PRESETS.map(([variant]) => styleOf(tone, "wallpaper", variant));
    const looks = seen.map((style) => [style.backgroundColor, style.backgroundImage, style.borderTopColor, style.boxShadow, style.backdropFilter].join("|"));
    check(new Set(looks).size === 4, `${tone}：四种预设各不相同`);
    const [card, frosted, glass] = seen.map(opacity);
    check(card === 1 && frosted < 1 && glass < frosted, `${tone}：普通卡片不透明，液态玻璃比磨砂玻璃更透（${[card, frosted, glass].map((value) => value.toFixed(2)).join("、")}）`);
    check(seen.map((style) => style.backdropFilter !== "none").join() === "false,true,true,false", `${tone}：只有两种玻璃模糊后面的内容`);
    check(seen.every((style) => style.animationName === "none" && parseFloat(style.transitionDuration) === 0), `${tone}：没有动画和过渡`);

    const own = [...document.querySelectorAll(`[data-tone=${tone}] .own`)].map((element) => getComputedStyle(element));
    const changed = own.map((style) => [style.backgroundColor, style.backgroundImage, style.borderTopColor, style.borderTopLeftRadius, style.boxShadow, style.paddingTop].join("|"));
    check(own.length === 5 && changed.every((look) => look === `${tone === "light" ? "rgb(255, 240, 210)" : "rgb(10, 20, 30)"}|none|rgb(200, 0, 0)|3px|none|5px`), `${tone}：公开变量盖得掉底色、边框、圆角、阴影和内边距，写在容器上或外层都行`);
    const inner = getComputedStyle(find(tone, "overrides", ".inner"));
    check(inner.backdropFilter === "none" && opacity(inner) > 0.9, `${tone}：玻璃里再放玻璃，里层不再模糊，换成看得清的底`);

    const guest = getComputedStyle(find(tone, "overrides", ".guest"));
    const preset = styleOf(tone, "plain", "card");
    const looksOf = (style: CSSStyleDeclaration) => [style.backgroundColor, style.borderTopColor, style.borderTopLeftRadius, style.boxShadow, style.paddingTop].join("|");
    check(looksOf(guest) === looksOf(preset) && looksOf(getComputedStyle(find(tone, "overrides", ".opened"))) !== looksOf(preset), `${tone}：换过底色的容器里开放插槽，别的插件放进来的容器还是预设的样子`);
    const handle = find(tone, "overrides", ".handle");
    check(handle.firstElementChild!.closest("[data-fuyu-drag-handle]") === handle && refs[tone] === handle && handle.id === `drag-${tone}` && handle.getAttribute("aria-live") === "polite" && handle.getAttribute("role") === "group", `${tone}：id、ref、data-*、aria-* 都到了元素上，拖动标记找得到`);

    const solid = () => BLURRED.every((variant) => { const style = styleOf(tone, "wallpaper", variant); return opacity(style) === 1 && style.backgroundImage === "none" && style.backdropFilter === "none"; });
    withMedia("prefers-reduced-transparency", () => check(solid(), `${tone}：系统降低透明度时，两种玻璃换成不透明底、不模糊`));
    const edge = styleOf(tone, "wallpaper", "outline").borderTopColor;
    withMedia("prefers-contrast", () => check(solid() && rgba(styleOf(tone, "wallpaper", "outline").borderTopColor)[3] > rgba(edge)[3], `${tone}：系统提高对比度时，玻璃不透明、描边更清楚`));
    withoutBlur(() => check(BLURRED.every((variant) => { const style = styleOf(tone, "wallpaper", variant); return opacity(style) > 0.9 && style.backdropFilter === "none"; }), `${tone}：不支持背景模糊时，两种玻璃用几乎不透明的底`));
    check(!solid(), `${tone}：恢复后两种玻璃又是透的`);
  }
  check(opacity(styleOf("dark", "plain", "card")) === 1 && styleOf("dark", "plain", "card").backgroundColor !== styleOf("light", "plain", "card").backgroundColor, "底色跟着深浅变");
  const named = document.querySelectorAll("[role=group][aria-label=今天的天气]");
  check(named.length === 2 && document.querySelectorAll(".fuyu-ui-surface[role]:not([aria-labelledby])").length === 2, "给了 ariaLabel 的容器读屏读得出名字，没给的不加角色");

  results.textContent = `${messages.join("\n")}\n\n全部 ${messages.length} 项检查通过。`;
  results.dataset.result = "passed";
}

run().catch((error: unknown) => {
  results.textContent = `${messages.join("\n")}\n\n✗ ${error instanceof Error ? error.message : String(error)}`;
  results.dataset.result = "failed";
});
