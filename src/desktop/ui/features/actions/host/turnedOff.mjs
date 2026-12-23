export const TURNED_OFF = "turned-off";

const SAID = Object.freeze({ "zh-CN": "已停用，后面的步骤没有运行", en: "Turned off, so the remaining steps did not run" });

export function turnedOffError(step, type) {
  return { step, type, code: TURNED_OFF, message: "the action was turned off or deleted, so the remaining steps did not run" };
}

export function failureMessage(error, lang) {
  return error.code === TURNED_OFF ? SAID[lang] : `step ${error.step} (${error.type}): ${error.message}`;
}
