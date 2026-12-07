// eslint-disable-next-line fuyu/review-sensitive -- listens to Windows WM_DEVICECHANGE and macOS /Volumes mount events
import { spawn } from "node:child_process";
import { watch, type FSWatcher } from "node:fs";

const DEBOUNCE_MS = 350;

const WINDOWS_WATCH_CS = [
  "using System;",
  "using System.Windows.Forms;",
  "public class FuyuDevWatch : NativeWindow {",
  "  public FuyuDevWatch() { CreateHandle(new CreateParams()); }",
  "  protected override void WndProc(ref Message m) {",
  "    if (m.Msg == 0x0219) {",
  "      int ev = m.WParam.ToInt32();",
  "      if (ev == 0x8000 || ev == 0x8004 || ev == 0x0007) {",
  "        Console.WriteLine(\"changed\");",
  "        Console.Out.Flush();",
  "      }",
  "    }",
  "    base.WndProc(ref m);",
  "  }",
  "}",
].join("\n");

const WINDOWS_WATCH_SCRIPT = [
  "Add-Type -AssemblyName System.Windows.Forms",
  `Add-Type -ReferencedAssemblies System.Windows.Forms -TypeDefinition '${WINDOWS_WATCH_CS}'`,
  "$w = New-Object FuyuDevWatch",
  "[System.Windows.Forms.Application]::Run()",
].join("; ");

export function startDriveWatcher(
  platform: string,
  onChange: () => void,
  schedule: (fn: () => void, ms: number) => () => void,
): () => void {
  if (process.env.FUYU_EXTERNAL_STORAGE_DRY_RUN === "1") return () => undefined;
  let disposed = false;
  let pendingCancel: (() => void) | null = null;
  const trigger = () => {
    if (disposed) return;
    if (pendingCancel) pendingCancel();
    pendingCancel = schedule(() => {
      pendingCancel = null;
      if (!disposed) onChange();
    }, DEBOUNCE_MS);
  };

  if (platform === "win32") {
    const child = spawn("powershell.exe", ["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", WINDOWS_WATCH_SCRIPT], {
      stdio: ["ignore", "pipe", "ignore"],
      windowsHide: true,
    });
    child.unref();
    (child.stdout as unknown as { unref?: () => void } | null)?.unref?.();
    child.stdout?.setEncoding("utf8");
    child.stdout?.on("data", (chunk) => {
      if (chunk.includes("changed")) trigger();
    });
    child.on("error", () => undefined);
    return () => {
      disposed = true;
      if (pendingCancel) pendingCancel();
      try {
        child.stdout?.removeAllListeners();
        child.stdout?.destroy();
        child.kill();
      } catch {
        return;
      }
    };
  }

  if (platform === "darwin") {
    let watcher: FSWatcher | null = null;
    try {
      watcher = watch("/Volumes", () => trigger());
      watcher.unref?.();
      watcher.on("error", () => undefined);
    } catch {
      watcher = null;
    }
    return () => {
      disposed = true;
      if (pendingCancel) pendingCancel();
      try {
        watcher?.close();
      } catch {
        return;
      }
    };
  }

  return () => {
    disposed = true;
    if (pendingCancel) pendingCancel();
  };
}
