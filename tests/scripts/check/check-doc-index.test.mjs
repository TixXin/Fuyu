import assert from "node:assert/strict";
import test from "node:test";
import { findMissingIndexEntries } from "../../../scripts/check/check-doc-index.mjs";

test("findMissingIndexEntries returns empty when all top-level dirs, architecture docs, and topic folders are indexed", () => {
  const trackedFiles = [
    "docs/README.md",
    "docs/privacy.md",
    "docs/features/foo.md",
    "docs/architecture/overview.md",
    "docs/architecture/history/old.md",
    "docs/research/README.md",
    "docs/research/agent/a.md",
    "docs/investigations/README.md",
    "docs/investigations/testing/t.md",
  ];
  const missing = findMissingIndexEntries({
    trackedFiles,
    docsReadme:
      "| [features/](features/) | | |\n| [architecture/](architecture/) | [overview](architecture/overview.md) | |\n| [research/](research/) | | |\n| [investigations/](investigations/README.md) | | |\n[privacy.md](privacy.md)",
    researchReadme: "| `agent/` | desc |",
    investigationsReadme: "| `testing/` | desc |",
  });
  assert.deepEqual(missing, []);
});

test("findMissingIndexEntries reports unindexed architecture docs, top-level docs, and topic folders", () => {
  const trackedFiles = [
    "docs/README.md",
    "docs/privacy.md",
    "docs/architecture/overview.md",
    "docs/architecture/new-plan.md",
    "docs/research/new-topic/a.md",
    "docs/investigations/new-area/b.md",
  ];
  const missing = findMissingIndexEntries({
    trackedFiles,
    docsReadme:
      "[architecture/](architecture/) [overview](architecture/overview.md) [research/](research/) [investigations/](investigations/README.md)",
    researchReadme: "| `agent/` | desc |",
    investigationsReadme: "| `testing/` | desc |",
  });
  assert.deepEqual(missing, [
    { indexFile: "docs/README.md", missing: "docs/privacy.md" },
    { indexFile: "docs/README.md", missing: "docs/architecture/new-plan.md" },
    { indexFile: "docs/research/README.md", missing: "docs/research/new-topic/" },
    { indexFile: "docs/investigations/README.md", missing: "docs/investigations/new-area/" },
  ]);
});
