import assert from "node:assert/strict";
import { test } from "node:test";
import { cardOf } from "../../../src/desktop/ui/features/actions/island/runModel.ts";
import { open, until } from "./actionsHostKit.mjs";

const COPY_TWICE = { format: 1, id: "local/twocopy1", version: "1.0.0", title: "Copy twice", accepts: { input: "none" }, surfaces: ["island"], steps: [{ type: "copy", text: "first" }, { type: "copy", text: "second" }] };
const COPY_ONCE = { ...COPY_TWICE, steps: [COPY_TWICE.steps[0]] };

async function openCopying(doc) {
  const copied = [];
  let release = () => undefined;
  const held = new Promise((resolve) => (release = resolve));
  const opened = await open({}, { methods: { "clipboard.copyText": async ({ text }) => (copied.push(text), await held, { ok: true }) } });
  await opened.actions.save({ doc });
  return { ...opened, copied, release };
}

const WAYS = {
  "turned off": (actions, id) => actions.setEnabled({ id, enabled: false }),
  deleted: (actions, id) => actions.remove({ id }),
  revoked: (actions, id) => actions.setRevoked({ id, revoked: { version: "1.0.0", reason: { "zh-CN": "有问题", en: "Broken" } } }),
};

for (const [how, stop] of Object.entries(WAYS)) {
  test(`an action ${how} while it runs finishes the step it is on, skips the rest and says so`, async () => {
    const { actions, copied, release } = await openCopying(COPY_TWICE);
    const running = actions.run({ id: COPY_TWICE.id, surface: "island" });
    assert.ok(await until(() => copied.length === 1));
    await stop(actions, COPY_TWICE.id);
    release();
    const result = await running;
    assert.deepEqual(copied, ["first"]);
    assert.deepEqual([result.state, result.error?.code, result.error?.step, result.error?.type], ["failed", "turned-off", 1, "copy"]);
    assert.equal(cardOf(result, "T", "en")?.code, "turned-off", "the island shows it");
  });
}

test("turning an action off during its last step does not spoil a run that did everything", async () => {
  const { actions, copied, release } = await openCopying(COPY_ONCE);
  const running = actions.run({ id: COPY_ONCE.id, surface: "island" });
  assert.ok(await until(() => copied.length === 1));
  await actions.setEnabled({ id: COPY_ONCE.id, enabled: false });
  release();
  assert.equal((await running).state, "done");
});

test("switching an action off while it is being saved keeps the new content", async () => {
  const { actions } = await open();
  await actions.save({ doc: COPY_ONCE });
  for (let round = 1; round <= 15; round += 1) {
    const title = `Round ${round}`;
    const enabled = round % 2 === 0;
    const flip = (on) => actions.setEnabled({ id: COPY_ONCE.id, enabled: on });
    await Promise.all([flip(enabled), flip(!enabled), flip(enabled), actions.save({ doc: { ...COPY_ONCE, title } })]);
    const entry = await actions.get({ id: COPY_ONCE.id });
    assert.deepEqual([entry.doc.title, entry.enabled], [title, enabled]);
  }
});
