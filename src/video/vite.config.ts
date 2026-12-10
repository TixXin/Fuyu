import { defineConfig, type Plugin } from "vite";
import react from "@vitejs/plugin-react";
import { releaseDatesPlugin } from "../../scripts/vite/release-dates.mjs";

const disableDevFrameProbe: Plugin = {
  name: "video-disable-dev-frame-probe",
  load(id) {
    if (id.replace(/\\/g, "/").endsWith("/src/desktop/ui/windows/island/devFrameProbe.ts")) return "export {};\n";
    return null;
  },
};

const capturing = process.env.VIDEO_CAPTURE === "1";

export default defineConfig({
  root: import.meta.dirname,
  plugins: [react(), releaseDatesPlugin(), disableDevFrameProbe],
  clearScreen: false,
  server: {
    port: 1430,
    strictPort: false,
    fs: { allow: ["../.."] },
    ...(capturing ? { hmr: false, watch: null } : {}),
  },
});
