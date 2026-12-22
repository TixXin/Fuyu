import { getSystemLevels, setSystemVolume } from "./api.ts";

export async function stepSystemVolume(percent: number) {
  const { volume } = await getSystemLevels();
  if (volume === null) return;
  const next = Math.round(volume * 100) + percent;
  await setSystemVolume(Math.min(100, Math.max(0, next)) / 100);
}
