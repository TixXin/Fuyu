export type Palette = {
  background: string;
  surface: string;
  border: string;
  text: string;
  textMuted: string;
  accent: string;
  onAccent: string;
  success: string;
  danger: string;
};

export const light: Palette = {
  background: "#f5f6f8",
  surface: "#ffffff",
  border: "#e3e5ea",
  text: "#14161a",
  textMuted: "#6b7280",
  accent: "#2f7cf6",
  onAccent: "#ffffff",
  success: "#1f9d55",
  danger: "#d64545",
};

export const dark: Palette = {
  background: "#0e0f12",
  surface: "#1a1c21",
  border: "#2a2d34",
  text: "#f2f3f5",
  textMuted: "#9aa0aa",
  accent: "#5b9bff",
  onAccent: "#0e0f12",
  success: "#3ccf7a",
  danger: "#ff6b6b",
};

export const space = { xs: 4, sm: 8, md: 12, lg: 16, xl: 24 };
export const radius = { sm: 8, md: 12, lg: 16 };
export const font = { caption: 12, body: 15, title: 17, large: 28 };
