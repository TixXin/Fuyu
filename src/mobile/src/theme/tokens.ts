export type Palette = {
  scheme: "light" | "dark";
  background: string;
  surface: string;
  group: string;
  fill: string;
  border: string;
  text: string;
  textMuted: string;
  subtle: string;
  ink: string;
  onInk: string;
  accent: string;
  onAccent: string;
  run: string;
  wait: string;
  success: string;
  successSoft: string;
  danger: string;
  dangerSoft: string;
};

export const light: Palette = {
  scheme: "light",
  background: "#f7f6f3",
  surface: "#ffffff",
  group: "#f1f0ec",
  fill: "#ebeae6",
  border: "rgba(24, 24, 30, 0.08)",
  text: "#141414",
  textMuted: "rgba(20, 20, 20, 0.6)",
  subtle: "rgba(20, 20, 20, 0.38)",
  ink: "#151515",
  onInk: "#ffffff",
  accent: "#151515",
  onAccent: "#ffffff",
  run: "#2f86d6",
  wait: "#b78300",
  success: "#1f9d6b",
  successSoft: "rgba(94, 214, 158, 0.16)",
  danger: "#d64545",
  dangerSoft: "rgba(214, 69, 69, 0.12)",
};

export const dark: Palette = {
  scheme: "dark",
  background: "#0c0c0d",
  surface: "#19191b",
  group: "#111113",
  fill: "#242427",
  border: "rgba(248, 246, 240, 0.08)",
  text: "#f5f4f0",
  textMuted: "rgba(245, 244, 240, 0.64)",
  subtle: "rgba(245, 244, 240, 0.4)",
  ink: "#f5f4f0",
  onInk: "#111111",
  accent: "#f5f4f0",
  onAccent: "#111111",
  run: "#6db6f4",
  wait: "#ffcd3c",
  success: "#5ed69e",
  successSoft: "rgba(94, 214, 158, 0.13)",
  danger: "#f2554c",
  dangerSoft: "rgba(242, 85, 76, 0.14)",
};

export const space = { xs: 4, sm: 8, md: 12, lg: 16, xl: 24 };
export const radius = { sm: 8, md: 12, lg: 16, xl: 22, xxl: 28, pill: 999 };
export const font = { caption: 12, body: 15, title: 17, large: 28, hero: 38 };
