import { spawnSync } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync, writeFileSync } from "node:fs";
import path from "node:path";
import { BANNER_DARK_FILE, BANNER_DIR, BANNER_LIGHT_FILE } from "./contributorsBanner.mjs";
import { DEFAULT_RAW_BASE_URL, SHOWCASE_TITLE } from "./contributorsIssueMentions.mjs";

function wrapPreviewHtml(gfmHtml, { title, darkFile, lightFile }) {
  return `<!DOCTYPE html>
<html lang="zh-CN" data-theme="auto">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width, initial-scale=1" />
<title>${title} — Preview</title>
<style>
  :root {
    color-scheme: light dark;
    --bg: #ffffff;
    --canvas: #f6f8fa;
    --border: #d0d7de;
    --text: #1f2328;
    --muted: #59636e;
    --link: #0969da;
    --code-bg: rgba(175, 184, 193, 0.2);
  }
  @media (prefers-color-scheme: dark) {
    :root[data-theme="auto"] {
      --bg: #0d1117;
      --canvas: #010409;
      --border: #30363d;
      --text: #e6edf3;
      --muted: #8b949e;
      --link: #4493f8;
      --code-bg: rgba(110, 118, 129, 0.4);
    }
  }
  :root[data-theme="dark"] {
    color-scheme: dark;
    --bg: #0d1117;
    --canvas: #010409;
    --border: #30363d;
    --text: #e6edf3;
    --muted: #8b949e;
    --link: #4493f8;
    --code-bg: rgba(110, 118, 129, 0.4);
  }
  :root[data-theme="light"] {
    color-scheme: light;
  }
  body {
    margin: 0;
    padding: 24px 16px 56px;
    background: var(--canvas);
    color: var(--text);
    font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", "Noto Sans", Helvetica, Arial, sans-serif;
    line-height: 1.6;
  }
  .toolbar {
    max-width: 960px;
    margin: 0 auto 14px;
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 12px;
    font-size: 13px;
    color: var(--muted);
  }
  .toolbar button {
    border: 1px solid var(--border);
    background: var(--bg);
    color: var(--text);
    border-radius: 6px;
    padding: 5px 12px;
    cursor: pointer;
    font-size: 12px;
  }
  .issue-box {
    max-width: 960px;
    margin: 0 auto;
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: 8px;
    overflow: hidden;
  }
  .issue-header {
    padding: 14px 20px;
    border-bottom: 1px solid var(--border);
    font-size: 20px;
    font-weight: 600;
  }
  .markdown-body {
    padding: 24px 28px 32px;
    font-size: 15px;
    word-wrap: break-word;
  }
  .markdown-body h2 {
    margin: 26px 0 14px;
    padding-bottom: 0.3em;
    border-bottom: 1px solid var(--border);
    font-size: 1.35em;
  }
  .markdown-body a { color: var(--link); text-decoration: none; }
  .markdown-body a:hover { text-decoration: underline; }
  .markdown-body table { border-collapse: collapse; width: 100%; margin: 12px 0; }
  .markdown-body td, .markdown-body th { padding: 10px 8px; border: 1px solid var(--border); }
  .markdown-body code { background: var(--code-bg); padding: 0.15em 0.4em; border-radius: 6px; font-size: 85%; }
  .markdown-body blockquote { margin: 12px 0; padding: 4px 16px; color: var(--muted); border-left: 3px solid var(--border); }
  .markdown-body sub { color: var(--muted); }
  .markdown-body hr { border: 0; border-top: 1px solid var(--border); margin: 24px 0; }
  .markdown-body img { max-width: 100%; }
</style>
</head>
<body>
  <div class="toolbar">
    <span>GitHub GFM Preview · 浮屿贡献者名册</span>
    <div>
      <button type="button" onclick="setTheme('dark')">深色 Dark</button>
      <button type="button" onclick="setTheme('light')">浅色 Light</button>
      <button type="button" onclick="setTheme('auto')">跟随系统 Auto</button>
    </div>
  </div>
  <article class="issue-box">
    <header class="issue-header">${title}</header>
    <main class="markdown-body">${gfmHtml}</main>
  </article>
  <script>
    function setTheme(mode) {
      document.documentElement.setAttribute("data-theme", mode);
      const pic = document.querySelector(".markdown-body picture");
      if (!pic) return;
      const img = pic.querySelector("img");
      const sources = pic.querySelectorAll("source");
      if (mode === "dark") {
        sources.forEach((s) => s.setAttribute("media", "not all"));
        if (img) img.setAttribute("src", "${darkFile}");
      } else if (mode === "light") {
        sources.forEach((s) => s.setAttribute("media", "not all"));
        if (img) img.setAttribute("src", "${lightFile}");
      } else {
        if (sources[0]) sources[0].setAttribute("media", "(prefers-color-scheme: dark)");
        if (sources[1]) sources[1].setAttribute("media", "(prefers-color-scheme: light)");
        if (img) img.setAttribute("src", "${darkFile}");
      }
    }
  </script>
</body>
</html>
`;
}

export function buildLocalPreview({
  bodyMarkdown,
  welcomeComments = [],
  previewDir,
  bannerDir = BANNER_DIR,
  avatarsDir,
  rawBaseUrl = DEFAULT_RAW_BASE_URL,
  repo = "TixXin/fuyu",
  spawn = spawnSync,
}) {
  const outDir = path.resolve(previewDir);
  const assetsOut = path.join(outDir, "assets");
  const avatarsOut = path.join(assetsOut, "avatars");
  mkdirSync(avatarsOut, { recursive: true });

  const darkSrc = path.join(bannerDir, BANNER_DARK_FILE);
  const lightSrc = path.join(bannerDir, BANNER_LIGHT_FILE);
  if (existsSync(darkSrc)) copyFileSync(darkSrc, path.join(assetsOut, BANNER_DARK_FILE));
  if (existsSync(lightSrc)) copyFileSync(lightSrc, path.join(assetsOut, BANNER_LIGHT_FILE));

  const bodyPath = path.join(outDir, "body.md");
  writeFileSync(bodyPath, bodyMarkdown, "utf8");
  if (welcomeComments.length > 0) {
    writeFileSync(path.join(outDir, "welcome-comments.md"), welcomeComments.join("\n\n---\n\n"), "utf8");
  }

  const payload = JSON.stringify({ mode: "gfm", context: repo, text: bodyMarkdown });
  const res = spawn("gh", ["api", "markdown", "--input", "-"], {
    encoding: "utf8",
    input: payload,
    maxBuffer: 25 * 1024 * 1024,
  });
  if (res.error) throw res.error;
  if (res.status !== 0) {
    throw new Error(`gh api markdown failed (${res.status}): ${(res.stderr || "").trim()}`);
  }
  let gfmHtml = res.stdout || "";

  const escapedBase = rawBaseUrl.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  gfmHtml = gfmHtml.replace(
    new RegExp(`${escapedBase}/docs/assets/contributors/(isles-(?:dark|light)\\.svg)(?:\\?[^"'\\s)]*)?`, "g"),
    "./assets/$1",
  );
  gfmHtml = gfmHtml.replace(
    new RegExp(`${escapedBase}/src/desktop/ui/features/updater/contributors/data/avatars/([^"'\\s)]+)`, "g"),
    (_, file) => {
      const decoded = decodeURIComponent(file);
      const src = avatarsDir ? path.join(avatarsDir, decoded) : "";
      if (src && existsSync(src)) copyFileSync(src, path.join(avatarsOut, decoded));
      return `./assets/avatars/${encodeURIComponent(decoded)}`;
    },
  );

  const htmlPath = path.join(outDir, "index.html");
  writeFileSync(
    htmlPath,
    wrapPreviewHtml(gfmHtml, {
      title: SHOWCASE_TITLE,
      darkFile: `./assets/${BANNER_DARK_FILE}`,
      lightFile: `./assets/${BANNER_LIGHT_FILE}`,
    }),
    "utf8",
  );
  return { outDir, htmlPath, bodyPath };
}
