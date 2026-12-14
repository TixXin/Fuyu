import assert from "node:assert/strict";
import test from "node:test";
import {
  findMissingReleaseNotes,
  formatMissingReleaseNotes,
  inspectReleaseNotes,
  isTestOnlySourceFile,
  isUserFacingFile,
  needsReleaseNote,
  parseGitLog,
} from "../../../scripts/check/check-release-notes.mjs";

test("isUserFacingFile includes app/plugin production code and excludes tests, docs, tasks, and CI", () => {
  assert.equal(isUserFacingFile("src/desktop/ui/windows/settings/SettingsWindow.tsx"), true);
  assert.equal(isUserFacingFile("src/desktop/tauri/crates/fuyu-kernel/src/home_dir/diagnostics.rs"), true);
  assert.equal(isUserFacingFile("src/desktop/tauri/crates/fuyu-kernel/src/todos/store.rs"), true);
  assert.equal(isUserFacingFile("src/desktop/tauri/crates/fuyu-platform/src/macos/shortcuts.rs"), true);
  assert.equal(isUserFacingFile("src/desktop/tauri/crates/fuyu-kernel/src/outlet_tests.rs"), false);
  assert.equal(isUserFacingFile("src/desktop/tauri/crates/fuyu-kernel/tests/headless_todos.rs"), false);
  assert.equal(isUserFacingFile("src/desktop/tauri/crates/fuyu-kernel/Cargo.toml"), false);
  assert.equal(isUserFacingFile("plugins/v3/official/weather/src/styles.css"), true);

  assert.equal(isTestOnlySourceFile("src/desktop/tauri/src/home_dir/tests.rs"), true);
  assert.equal(isTestOnlySourceFile("src/desktop/tauri/src/plugin_kernel/v2_migration_tests.rs"), true);
  assert.equal(isTestOnlySourceFile("plugins/v3/official/alarm/test/alarm.test.mjs"), true);
  assert.equal(isUserFacingFile("src/desktop/tauri/src/home_dir/tests.rs"), false);
  assert.equal(isUserFacingFile("tests/unit/system/diagnostic-summary.test.mjs"), false);
  assert.equal(isUserFacingFile("docs/tasks/F/F86.md"), false);
  assert.equal(isUserFacingFile("scripts/mq/land-check.mjs"), false);
  assert.equal(isUserFacingFile(".github/workflows/ci.yml"), false);
});

test("needsReleaseNote requires feat/fix/perf commits modifying user-facing code and skips internal scopes or non-feature commits", () => {
  assert.equal(needsReleaseNote({ subject: "feat(market): add curation", files: ["src/desktop/ui/windows/settings/PluginMarketView.tsx"] }), true);
  assert.equal(needsReleaseNote({ subject: "fix(macos): avoid crash", files: ["src/desktop/tauri/src/macos/webview_crash.rs"] }), true);
  assert.equal(needsReleaseNote({ subject: "perf(runtime): reduce polling", files: ["src/desktop/ui/features/calendar/useCalendar.ts"] }), true);
  assert.equal(needsReleaseNote({ subject: "fix(weather): high contrast bar", files: ["plugins/v3/official/weather/src/styles.css"] }), true);

  assert.equal(needsReleaseNote({ subject: "docs(tasks): archive F86", files: ["docs/tasks/0-archive/F/F86.md"] }), false);
  assert.equal(needsReleaseNote({ subject: "refactor(settings): split helper", files: ["src/desktop/ui/windows/settings/api.ts"] }), false);
  assert.equal(needsReleaseNote({ subject: "test(home): add unit tests", files: ["src/desktop/tauri/src/home_dir/tests.rs"] }), false);
  assert.equal(needsReleaseNote({ subject: "fix(tests): update snapshot", files: ["tests/regression/snapshots/plugin/plugin-page.html"] }), false);
  assert.equal(needsReleaseNote({ subject: "feat(tasks): reserve id atomically", files: ["scripts/tasks/tasks.mjs"] }), false);
  assert.equal(needsReleaseNote({ subject: "fix(ci): cache node modules", files: [".github/workflows/ci.yml"] }), false);
  assert.equal(needsReleaseNote({ subject: "feat(dev): preview lane helper", files: ["src/desktop/tauri/src/dev_lane.rs"] }), false);
  assert.equal(needsReleaseNote({ subject: "feat(island-lab): add simulator override", files: ["src/desktop/ui/windows/island/IslandApp.tsx"] }), false);
  assert.equal(needsReleaseNote({ subject: "fix(home): only rust test", files: ["src/desktop/tauri/src/home_dir/tests.rs"] }), false);
});

test("inspectReleaseNotes validates both Chinese and English lines and rejects placeholders", () => {
  const ok = inspectReleaseNotes("Summary\n\nRelease note: **诊断摘要**：支持一键复制\nRelease note (en): **Diagnostic summary**: copy in one click\n");
  assert.deepEqual(ok, { hasZh: true, hasEn: true, missing: [] });

  const onlyZh = inspectReleaseNotes("Release note: 只写了中文\n");
  assert.deepEqual(onlyZh, { hasZh: true, hasEn: false, missing: ["Release note (en):"] });

  const placeholder = inspectReleaseNotes("Release note: -\nRelease note (en): TODO\n");
  assert.deepEqual(placeholder, { hasZh: false, hasEn: false, missing: ["Release note:", "Release note (en):"] });
});

test("findMissingReleaseNotes and formatMissingReleaseNotes list missing commits and actionable guidance", () => {
  const missing = findMissingReleaseNotes([
    {
      hash: "aaaa111",
      subject: "feat(island): add smooth scroll",
      body: "feat(island): add smooth scroll\n\nRelease note: 支持平滑滚动\nRelease note (en): Support smooth scrolling\n",
      files: ["src/desktop/ui/windows/island/IslandApp.tsx"],
    },
    {
      hash: "bbbb222",
      subject: "fix(todos): preserve archived note",
      body: "fix(todos): preserve archived note\n\nDetails only.\n",
      files: ["src/desktop/ui/features/todos/useTodoArchives.ts", "tests/unit/todo/todos.test.mjs"],
    },
    {
      hash: "cccc333",
      subject: "perf(audio): lower idle poll rate",
      body: "perf(audio): lower idle poll rate\n\nRelease note: 降低音频空闲轮询频率\n",
      files: ["src/desktop/tauri/src/media_control/mod.rs"],
    },
    {
      hash: "dddd444",
      subject: "fix(docs): typo",
      body: "fix(docs): typo\n",
      files: ["docs/README.md"],
    },
  ]);

  assert.equal(missing.length, 2);
  assert.deepEqual(missing[0], {
    hash: "bbbb222",
    subject: "fix(todos): preserve archived note",
    missing: ["Release note:", "Release note (en):"],
    files: ["src/desktop/ui/features/todos/useTodoArchives.ts"],
  });
  assert.deepEqual(missing[1], {
    hash: "cccc333",
    subject: "perf(audio): lower idle poll rate",
    missing: ["Release note (en):"],
    files: ["src/desktop/tauri/src/media_control/mod.rs"],
  });

  const lines = formatMissingReleaseNotes(missing);
  assert.ok(lines[0].includes("2 个用户可见提交缺少 Release note"));
  assert.ok(lines.some((line) => line.includes("bbbb222") && line.includes("缺 Release note:、Release note (en):")));
  assert.ok(lines.some((line) => line.includes("cccc333") && line.includes("缺 Release note (en):")));
  assert.ok(lines.some((line) => line.includes("git commit --amend")));
  assert.deepEqual(formatMissingReleaseNotes([]), []);
});

test("parseGitLog parses commit metadata, multiline bodies, and file lists cleanly", () => {
  const raw = [
    "<<<FUYU_COMMIT>>>abc1234\x1ffix(tray): keep menu open\x1ffix(tray): keep menu open\n\nBody line\n<<<FUYU_FILES>>>",
    "src/desktop/tauri/src/tray.rs",
    "tests/unit/tray.test.mjs",
    "",
    "<<<FUYU_COMMIT>>>def5678\x1fdocs(tasks): done\x1fdocs(tasks): done\n<<<FUYU_FILES>>>",
    "docs/tasks/0-archive/F/F86.md",
  ].join("\n");
  const parsed = parseGitLog(raw);
  assert.equal(parsed.length, 2);
  assert.equal(parsed[0].hash, "abc1234");
  assert.equal(parsed[0].subject, "fix(tray): keep menu open");
  assert.deepEqual(parsed[0].files, ["src/desktop/tauri/src/tray.rs", "tests/unit/tray.test.mjs"]);
  assert.equal(parsed[1].hash, "def5678");
});
