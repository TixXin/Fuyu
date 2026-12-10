import { useState } from "react";
import { sfx } from "../../utils/sfx";
import type { HudFlash } from "./SandboxIslandBar";

export function useSandboxHud(zh: boolean) {
  const [volume, setVolume] = useState(72);
  const [brightness, setBrightness] = useState(84);
  const [capsLock, setCapsLock] = useState(false);
  const [micActive, setMicActive] = useState(true);
  const [airpodsPct, setAirpodsPct] = useState(92);
  const [hudFlash, setHudFlash] = useState<HudFlash | null>(null);

  const handleTriggerHud = (kind: "volume" | "brightness" | "caps" | "privacy" | "battery", val?: number) => {
    sfx.click();
    if (kind === "volume" && val !== undefined) {
      setVolume(val);
      setHudFlash({ label: `${zh ? "音量" : "Volume"} ${val}%`, value: val, icon: "vol" });
    } else if (kind === "brightness" && val !== undefined) {
      setBrightness(val);
      setHudFlash({ label: `${zh ? "亮度" : "Brightness"} ${val}%`, value: val, icon: "sun" });
    } else if (kind === "caps") {
      const next = !capsLock;
      setCapsLock(next);
      setHudFlash({ label: next ? "CAPS LOCK ON" : "CAPS LOCK OFF", value: next ? 100 : 0, icon: "caps" });
    } else if (kind === "privacy") {
      const next = !micActive;
      setMicActive(next);
      setHudFlash({
        label: next ? (zh ? "麦克风占用 · Zoom" : "Mic active · Zoom") : (zh ? "传感器已释放" : "Sensors idle"),
        value: next ? 100 : 0,
        icon: "priv",
      });
    } else if (kind === "battery") {
      const next = airpodsPct > 25 ? airpodsPct - 7 : 98;
      setAirpodsPct(next);
      setHudFlash({ label: `AirPods Pro · ${next}%`, value: next, icon: "bat" });
    }
    window.setTimeout(() => setHudFlash(null), 2600);
  };

  return { volume, brightness, capsLock, micActive, airpodsPct, hudFlash, setHudFlash, handleTriggerHud };
}
