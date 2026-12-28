import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { fillManifest, TEST_IDENTITY } from "../../../scripts/msix/manifest.mjs";
import { IDENTITIES, tauriConfig } from "../../../src/fuyu/app/packaging/windows/identity.mjs";

const TAURI = new URL("../../../src/desktop/tauri/", import.meta.url);
const OURS = ["fuyu", "fuyuaction"];

const extensionsOf = (config) => (config.bundle?.fileAssociations ?? []).flatMap((association) => association.ext).sort();

test("Windows packages claim only Fuyu's own file types, because the only program offered for a type becomes its default", () => {
  assert.deepEqual(extensionsOf(JSON.parse(readFileSync(new URL("tauri.conf.json", TAURI), "utf8"))), OURS);

  const manifest = fillManifest(readFileSync(new URL("msix/AppxManifest.xml.in", TAURI), "utf8"), TEST_IDENTITY, "1.0.0.0");
  const claimed = [...manifest.matchAll(/<(?:\w+:)?FileType\b[^>]*>\s*\.?([^<\s]+)\s*</g)].map((match) => match[1].toLowerCase()).sort();
  assert.deepEqual(claimed, OURS);
  assert.doesNotMatch(manifest, /SupportsAnyFileType/);

  for (const [name, identity] of Object.entries(IDENTITIES)) {
    const extensions = extensionsOf(tauriConfig(identity, "1.0.0", {}));
    assert.deepEqual(extensions.filter((extension) => !OURS.includes(extension)), [], name);
  }
});
