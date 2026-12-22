import { render } from "../../packages/plugin-cli/scripts/gen-preview-styles.mjs";

export const STYLES_FILE = "packages/plugin-cli/src/preview/app-styles.json";
const GENERATOR = "packages/plugin-cli/scripts/gen-preview-styles.mjs";

export function checkAppStyles(ctx) {
  if (!ctx.changed.some((file) => file === STYLES_FILE || file === GENERATOR || file.endsWith(".css"))) return false;
  const saved = ctx.readBlob(ctx.cwd, ctx.head, STYLES_FILE);
  if (saved === null) return false;
  let sources;
  try {
    sources = JSON.parse(saved).sources;
  } catch (error) {
    ctx.fail("app-styles", STYLES_FILE, `不是合法的 JSON：${error.message}`);
    return true;
  }
  const touched = ctx.changed.filter((file) => file === STYLES_FILE || file === GENERATOR || sources.includes(file));
  if (!touched.length) return false;
  let missing = null;
  const next = render((file) => {
    const text = ctx.readBlob(ctx.cwd, ctx.head, file);
    if (text === null) missing ??= file;
    return text ?? "";
  });
  const blame = touched.find((file) => file !== STYLES_FILE) ?? STYLES_FILE;
  if (missing) ctx.fail("app-styles", blame, `样式来源 ${missing} 不在这个提交里`);
  else if (next.replaceAll("\r\n", "\n") !== saved.replaceAll("\r\n", "\n")) {
    ctx.fail("app-styles", blame, `改了插件页样式没重新生成 ${STYLES_FILE}：跑 node ${GENERATOR} 并提交`);
  }
  return true;
}
