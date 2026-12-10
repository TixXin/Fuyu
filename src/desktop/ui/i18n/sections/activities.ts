export type ActivitiesText = {
  states: Record<"running" | "waiting" | "success" | "failed", string>;
  label: (name: string, title: string, state: string) => string;
  more: (count: number) => string;
  sent: string;
  pressFailed: string;
};

export const zhCN: ActivitiesText = {
  states: { running: "进行中", waiting: "等你处理", success: "完成", failed: "失败" },
  label: (name, title, state) => `${name}：${title}，${state}`,
  more: (count) => `还有 ${count} 项`,
  sent: "已发送",
  pressFailed: "没送到，这项活动可能已经结束",
};

export const en: ActivitiesText = {
  states: { running: "In progress", waiting: "Needs you", success: "Done", failed: "Failed" },
  label: (name, title, state) => `${name}: ${title}, ${state}`,
  more: (count) => `${count} more`,
  sent: "Sent",
  pressFailed: "Not delivered; the activity may have ended",
};
