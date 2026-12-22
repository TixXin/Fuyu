import assert from "node:assert/strict";
import test from "node:test";

import { materialPatch, rememberOwnLook, stylePresetPatch } from "../../../src/desktop/ui/features/desktop-widgets/stylePresets.ts";
import { wallpaperPlacement } from "../../../src/desktop/ui/lib/theme/wallpaperSlice.ts";
import { relativeLuminance } from "../../../src/desktop/ui/utils/color.ts";
import {
  canvasScreenOrigin,
  cardScreenRect,
  glassGuard,
  wallpaperOffsetInCard,
} from "../../../src/desktop/ui/windows/desktop-widgets/glassBackdrop.ts";

const THEMES = {
  dark: { base: "#030303", ink: "#f8f6f0", main: 0.96, secondary: 0.68, sheen: 0.16 },
  light: { base: "#f2f2f5", ink: "#18181e", main: 0.94, secondary: 0.7, sheen: 0.42 },
};

const channels = (hex) => [1, 3, 5].map((at) => Number.parseInt(hex.slice(at, at + 2), 16));
const hexOf = (rgb) => `#${rgb.map((value) => Math.round(value).toString(16).padStart(2, "0")).join("")}`;
const over = (top, alpha, under) => hexOf(channels(top).map((value, index) => value * alpha + channels(under)[index] * (1 - alpha)));
const contrast = (a, b) => {
  const [hi, lo] = [relativeLuminance(a), relativeLuminance(b)].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
};

function assertReadable(guard, behind, theme, label) {
  const { base, ink, main, secondary, sheen } = THEMES[theme];
  for (let opacity = 0; opacity <= 100; opacity += 2) {
    const glass = over(base, opacity / 100, over(base, guard, behind));
    for (const shine of [0, sheen]) {
      const under = over("#ffffff", shine, glass);
      const at = `${label}, ${theme}, opacity ${opacity}, sheen ${shine}, guard ${guard}`;
      const [text, note] = [main, secondary].map((alpha) => contrast(over(ink, alpha, under), under));
      assert.ok(text >= 4.5, `${at}: main text ${text.toFixed(2)}`);
      assert.ok(note >= 3, `${at}: secondary text ${note.toFixed(2)}`);
    }
  }
}

const grey = (value) => {
  const pixels = new Uint8ClampedArray(64 * 114 * 4).fill(value);
  return { width: 64, height: 114, pixels };
};

const MONITOR = { x: 0, y: 0, width: 1920, height: 1080, image: "data:portrait" };
const guardFor = (theme, card, { color, shade, fit = "fit" }) => {
  const wallpapers = { fit, color, monitors: [MONITOR] };
  return glassGuard({
    placed: wallpaperPlacement(wallpapers, card, () => ({ width: 540, height: 960 })),
    fit,
    sample: grey(shade),
    card,
    baseBgHex: THEMES[theme].base,
  });
};

const CARDS = {
  "in the left border": { x: 32, y: 32, width: 320, height: 160 },
  "in the right border": { x: 1568, y: 32, width: 320, height: 160 },
  "half on the image": { x: 500, y: 32, width: 320, height: 160 },
};

test("iOS glass keeps text readable over the borders a fitted wallpaper leaves", () => {
  for (const [place, card] of Object.entries(CARDS)) {
    assertReadable(guardFor("light", card, { color: "#000000", shade: 255 }), "#000000", "light", place);
    assertReadable(guardFor("dark", card, { color: "#ffffff", shade: 0 }), "#ffffff", "dark", place);
  }
});

test("a fitted wallpaper's border colour does not count for a card that is entirely on the image", () => {
  const card = { x: 700, y: 32, width: 320, height: 160 };
  assert.equal(guardFor("light", card, { color: "#000000", shade: 255 }), 0);
  assert.equal(guardFor("light", { ...card, x: 32 }, { color: "#000000", shade: 255, fit: "stretch" }), 0);
});

test("iOS glass keeps text readable at any opacity when the wallpaper cannot be read", () => {
  const card = CARDS["in the left border"];
  const placed = { image: "data:portrait", color: "#000000", target: MONITOR };
  for (const theme of ["dark", "light"]) {
    for (const behind of ["#000000", "#ffffff"]) {
      const baseBgHex = THEMES[theme].base;
      assertReadable(glassGuard({ placed: null, fit: "fill", sample: null, card, baseBgHex }), behind, theme, `no wallpaper, ${behind} behind`);
      assertReadable(glassGuard({ placed, fit: "fill", sample: null, card, baseBgHex }), behind, theme, `no pixels, ${behind} behind`);
    }
  }
});

function popover(appearance) {
  let current = appearance;
  let own = null;
  const patch = (next) => {
    current = Object.fromEntries(Object.entries({ ...current, ...next }).filter(([, value]) => value !== undefined));
  };
  return {
    preset: (id) => {
      own = rememberOwnLook(own, current, current.material ?? "solid");
      patch(stylePresetPatch(id));
    },
    material: (id) => patch(materialPatch(current, id, own)),
    tune: patch,
    get look() { return current; },
  };
}

test("trying presets and going back to the original material brings back the card's own opacity and blur", () => {
  const own = { material: "liquid-glass", opacity: 40, blur: 12 };
  const card = popover(own);
  card.preset("ios-glass");
  card.tune({ opacity: 72, blur: 36 });
  card.preset("ios-solid");
  card.material("liquid-glass");
  assert.deepEqual(card.look, own);
});

test("trying a preset does not cost the card its own opacity and blur on the way through another material", () => {
  const card = popover({ material: "liquid-glass", opacity: 40, blur: 12 });
  card.preset("ios-glass");
  card.material("solid");
  assert.deepEqual(card.look, { material: "solid", opacity: 40, blur: 12 });
});

test("a card that followed the global opacity follows it again after a preset, and what was tuned meanwhile is kept on another material", () => {
  const card = popover({});
  card.preset("ios-solid");
  card.material("solid");
  assert.deepEqual(card.look, { material: "solid" });
  card.preset("ios-glass");
  card.tune({ opacity: 60 });
  card.material("frameless");
  assert.deepEqual(card.look, { material: "frameless", opacity: 60 });
});

test("the wallpaper in a glass card lines up with the desktop at 100%, 125% and 150% scaling", () => {
  const image = { width: 960, height: 540 };
  for (const scale of [1, 1.25, 1.5]) {
    for (const [monitorX, taskbar] of [[0, 0], [2560, 0], [-2560, 60]]) {
      const monitor = { x: monitorX, y: 0, width: 2560, height: 1440, image: "data:wide" };
      const work = { workX: monitorX / scale, workY: taskbar / scale };
      const card = { x: 368, y: 224, width: 160, height: 176 };
      const origin = canvasScreenOrigin(work, `${monitorX},0:2560x1440`, scale);
      const rect = cardScreenRect(origin, card, scale);
      const { target } = wallpaperPlacement({ fit: "fill", color: "#000000", monitors: [monitor] }, rect, () => image);
      const drawn = wallpaperOffsetInCard(target, rect, scale);
      const at = `${scale * 100}%, monitor at ${monitorX}, taskbar ${taskbar}`;
      const near = (value, expected, what) => assert.ok(Math.abs(value - expected) < 0.01, `${at}: ${what} ${value}, expected ${expected}`);
      near(card.x + drawn.x, 0, "left edge of the wallpaper on the canvas");
      near(card.y + drawn.y, -taskbar / scale, "top edge of the wallpaper on the canvas");
      near(drawn.width, 2560 / scale, "wallpaper width");
      near(drawn.height, 1440 / scale, "wallpaper height");
    }
  }
});

test("before the canvas reports its work area the glass falls back to the monitor's own origin", () => {
  assert.deepEqual(canvasScreenOrigin({}, "-2560,120:2560x1440", 1.5), { x: -2560, y: 120 });
  assert.deepEqual(canvasScreenOrigin({}, null, 1.5), { x: 0, y: 0 });
});
