import assert from "node:assert/strict";
import test from "node:test";
import { islandEnvelope, rememberOpenIsland } from "../../../src/desktop/ui/windows/onboarding/islandEnvelope.ts";
import { cardPlacement } from "../../../src/desktop/ui/windows/onboarding/placement.ts";
import { islandDemoUntil, parseWelcome } from "../../../src/desktop/ui/windows/onboarding/storage.ts";

const screen = { width: 1920, height: 1040 };
const island = { x: 830, y: 0, width: 260, height: 38, expanded: false };

const overlaps = (placement, spot) =>
  placement.left < spot.x + spot.width &&
  placement.left + placement.width > spot.x &&
  placement.top < spot.y + spot.height;

test("the stage card sits comfortably below the closed island, centred on it", () => {
  const placement = cardPlacement(island, screen);
  assert.equal(placement.width, 760);
  assert.equal(placement.top, 108);
  assert.equal(placement.left + placement.width / 2, 960);
  assert.equal(placement.centered, false);
});

test("the card stays on screen when the island is near an edge", () => {
  assert.equal(cardPlacement({ ...island, x: 0 }, screen, "compact").left, 16);
  const right = cardPlacement({ ...island, x: 1900 }, screen, "compact");
  assert.equal(right.left + right.width, 1904);
  assert.equal(cardPlacement(island, { width: 400, height: 900 }, "stage").width, 368);
});

test("the open island never covers the card and always transitions via top", () => {
  const shortOpen = { x: 680, y: 0, width: 560, height: 300, expanded: true };
  const tallOpen = { x: 680, y: 0, width: 560, height: 740, expanded: true };
  assert.equal(cardPlacement(shortOpen, screen, "compact").top, 324);
  assert.equal(cardPlacement(tallOpen, screen, "compact").left, 1264);
  for (const spot of [shortOpen, tallOpen]) {
    const place = cardPlacement(spot, screen, "compact");
    assert.ok(typeof place.top === "number");
    assert.ok(!overlaps(place, spot));
  }
  const leftSide = cardPlacement({ ...tallOpen, x: 1300 }, screen, "compact");
  assert.equal(leftSide.left + leftSide.width, 1276);
});

test("bottom and side-docked islands keep the card safely out of the way", () => {
  const bottomIsland = { x: 800, y: 980, width: 320, height: 40, expanded: false };
  const aboveBottom = cardPlacement(bottomIsland, screen, "stage");
  assert.ok(aboveBottom.top + aboveBottom.maxHeight < bottomIsland.y);

  const leftSideIsland = { x: 0, y: 400, width: 44, height: 180, expanded: false };
  const besideLeft = cardPlacement(leftSideIsland, screen, "stage");
  assert.ok(besideLeft.left >= leftSideIsland.width + 24);
});

test("workspace and wide layout centre a wider card safely below the top island", () => {
  const wide = cardPlacement(island, screen, "wide", true);
  assert.equal(wide.width, 660);
  assert.equal(wide.centered, true);
  assert.equal(wide.left + wide.width / 2, 960);
  assert.ok(wide.top >= island.height + 24);
});

test("without an island the card centres safely on screen", () => {
  const placement = cardPlacement(null, screen);
  assert.equal(placement.centered, true);
  assert.equal(placement.left + placement.width / 2, 960);
  assert.ok(placement.top > 0);
});

test("safe insets keep the card clear of macOS menu bar and bottom or side Dock", () => {
  const macScreen = { width: 1512, height: 982 };
  const macIsland = { x: 626, y: 0, width: 260, height: 38, expanded: false };
  const withBottomDock = cardPlacement(macIsland, macScreen, "stage", false, { top: 37, bottom: 88, left: 0, right: 0 });
  assert.ok(withBottomDock.top + withBottomDock.maxHeight <= macScreen.height - 88 - 16);

  const withLeftDock = cardPlacement(null, macScreen, "stage", true, { top: 37, bottom: 0, left: 80, right: 0 });
  assert.ok(withLeftDock.left >= 80 + 16);
  assert.ok(withLeftDock.top >= 37 + 16);
});

test("on small or high-scale screens the card, footer included, stays on screen and clear of a docked island", () => {
  const screens = [[1366, 768], [1280, 720], [1440, 900], [1920, 1080]].flatMap(([width, height]) =>
    [1, 1.25, 1.5, 1.75].map((scale) => ({ width: Math.floor(width / scale), height: Math.floor((height - 48) / scale) })),
  );
  for (const view of screens) {
    const spots = [
      null,
      { x: view.width / 2 - 130, y: 0, width: 260, height: 38, expanded: false },
      { x: view.width / 2 - 280, y: 0, width: 560, height: 344, expanded: true },
      { x: view.width / 2 - 280, y: 0, width: 560, height: view.height, expanded: true },
      { x: view.width / 2 - 160, y: view.height - 40, width: 320, height: 40, expanded: false },
      { x: 0, y: view.height / 3, width: 44, height: 180, expanded: false },
      { x: view.width - 44, y: view.height / 3, width: 44, height: 180, expanded: false },
    ];
    for (const spot of spots) {
      for (const layout of ["compact", "wide", "stage"]) {
        for (const workspace of [false, true]) {
          const place = cardPlacement(spot, view, layout, workspace);
          const where = `${view.width}x${view.height} ${JSON.stringify(spot)} ${layout} workspace=${workspace}`;
          assert.ok(place.top >= 16 && place.top + place.maxHeight <= view.height - 16, `bottom edge on screen: ${where}`);
          assert.ok(place.left >= 16 && place.left + place.width <= view.width - 16, `sides on screen: ${where}`);
          if (spot && spot.height === 180 && view.width - 44 - 24 - 32 >= 480) assert.ok(!overlaps(place, spot), `clear of the docked island: ${where}`);
        }
      }
    }
  }
});

const sharesArea = (place, spot) =>
  place.left < spot.x + spot.width &&
  place.left + place.width > spot.x &&
  place.top < spot.y + spot.height &&
  place.top + place.maxHeight > spot.y;

test("an open panel leaves the card alone whenever there is room beside or below it", () => {
  const screens = [[1366, 768], [1920, 1080]].flatMap(([width, height]) =>
    [1, 1.25, 1.5, 1.75].map((scale) => ({ width: Math.floor(width / scale), height: Math.floor((height - 48) / scale) })),
  );
  for (const view of screens) {
    for (const [panelWidth, panelHeight] of [[510, 446], [560, 344], [560, 300]]) {
      const panels = [
        { x: Math.round(view.width / 2 - panelWidth / 2), y: 0, width: panelWidth, height: panelHeight, expanded: true },
        { x: 0, y: 0, width: panelWidth, height: panelHeight, expanded: true },
        { x: view.width - panelWidth, y: 0, width: panelWidth, height: panelHeight, expanded: true },
      ];
      for (const panel of panels) {
        const besideRoom = Math.max(view.width - 16 - (panel.x + panel.width + 24), panel.x - 24 - 16);
        const belowRoom = view.height - 16 - (panel.y + panel.height + 24);
        const fits = besideRoom >= 340 || belowRoom >= 240;
        for (const layout of ["compact", "wide", "stage"]) {
          for (const workspace of [false, true]) {
            const place = cardPlacement(panel, view, layout, workspace);
            const where = `${view.width}x${view.height} ${JSON.stringify(panel)} ${layout} workspace=${workspace}`;
            assert.ok(place.left >= 16 && place.left + place.width <= view.width - 16, `sides on screen: ${where}`);
            assert.ok(place.top >= 16 && place.top + place.maxHeight <= view.height - 16, `bottom on screen: ${where}`);
            if (fits) assert.ok(!sharesArea(place, panel), `clear of the open panel: ${where}`);
          }
        }
      }
    }
  }
});

test("during setup the card keeps clear of the panel it saw open, so closing the island does not move it", () => {
  const view = { width: 1097, height: 589 };
  const column = { x: 0, y: 200, width: 44, height: 180, expanded: false };
  const open = { x: 0, y: 0, width: 510, height: 446, expanded: true };
  const memory = rememberOpenIsland(rememberOpenIsland(null, column), open);
  assert.deepEqual(memory, open);
  assert.deepEqual(rememberOpenIsland(memory, column), open);

  const whileOpen = cardPlacement(islandEnvelope(open, memory), view, "wide", true);
  const afterClose = cardPlacement(islandEnvelope(column, memory), view, "wide", true);
  assert.deepEqual(afterClose, whileOpen);
  assert.ok(!sharesArea(afterClose, open));
  assert.ok(!sharesArea(afterClose, column));

  const movedRight = { x: view.width - 44, y: 200, width: 44, height: 180, expanded: false };
  assert.equal(rememberOpenIsland(memory, movedRight), null);
  assert.equal(rememberOpenIsland(memory, null), null);
  assert.deepEqual(islandEnvelope(movedRight, null), movedRight);
});

test("welcome requests: fresh ones carry their kind, old or broken ones are ignored", () => {
  const now = 1_000_000;
  assert.equal(parseWelcome(JSON.stringify({ kind: "hello", requestedAt: now - 100 }), now), "hello");
  assert.equal(parseWelcome(JSON.stringify({ requestedAt: now }), now), "ready");
  assert.equal(parseWelcome(JSON.stringify({ kind: "hello", requestedAt: now - 10_000 }), now), null);
  assert.equal(parseWelcome("{", now), null);
  assert.equal(parseWelcome(null, now), null);
});

test("the demo's end time is read leniently", () => {
  assert.equal(islandDemoUntil(JSON.stringify({ until: 42 })), 42);
  assert.equal(islandDemoUntil("{}"), 0);
  assert.equal(islandDemoUntil("nope"), 0);
  assert.equal(islandDemoUntil(null), 0);
});
