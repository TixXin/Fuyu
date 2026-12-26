import { readFileSync } from "node:fs";

const SOURCE = new URL("../fuyu/src/update/mod.rs", import.meta.url);

export function dataFormat(text = readFileSync(SOURCE, "utf8")) {
  const found = /^pub const DATA_FORMAT: u32 = (\d+);/m.exec(text);
  if (!found) throw new Error("DATA_FORMAT is not where the packaging looks for it");
  return Number(found[1]);
}

export function askAboutDataFormat() {
  console.warn(
    `请确认：DATA_FORMAT 现在是 ${dataFormat()}。上个正式版以来改过任何数据格式（主程序或随包插件），就先把它加一再打包，否则退回旧版时旧版会打开改过的数据。`,
  );
}
