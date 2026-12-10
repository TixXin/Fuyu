export const DESKTOP_UI_DIR = "src";
export const OTHER_APP_DIRS = ["src/website", "src/mobile"];

export function isOtherAppDir(relativePath) {
  const path = relativePath.split("\\").join("/");
  return OTHER_APP_DIRS.some((dir) => path === dir || path.startsWith(`${dir}/`));
}
