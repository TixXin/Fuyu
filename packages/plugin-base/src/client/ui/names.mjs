export const SIZES = ["sm", "md"];

export const classes = (...names) => names.filter(Boolean).join(" ");
export const pick = (value, allowed, fallback) => (allowed.includes(value) ? value : fallback);
