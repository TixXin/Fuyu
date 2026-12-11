import { EMPTY_STATE, METHODS, type AskState } from "../src/model.ts";

const NOW = Date.parse("2026-12-10T15:20:00");

const state: AskState = {
  ...EMPTY_STATE,
  status: "done",
  selection: "Idempotence means that applying an operation several times has the same effect as applying it once.",
  app: "Safari",
  source: "accessibility",
  mode: "explain",
  answer:
    "“幂等”指同一个操作做一次和做很多次，结果都一样。\n\n比如按电梯的“上楼”按钮：按一次是叫电梯，再按几次也只是同一个请求。写接口时把“支付”“下单”设计成幂等，网络重试就不会重复扣款。",
  updatedAt: NOW,
};

export default {
  now: NOW,
  locale: "zh-CN",
  host: {
    calls: {
      [METHODS.getState]: state,
    },
  },
  shots: [{ slot: "island.page/v1", file: "answer.png" }],
};
