import { ipc, locale } from "./pluginPageMocks";

export async function checkNodeImport({
  check,
  click,
  settle,
  within,
}: {
  check: (condition: unknown, message: string) => void;
  click: (element: Element | null | undefined) => Promise<void>;
  settle: (ms?: number) => Promise<void>;
  within: (key: string, selector: string) => HTMLElement | null;
}) {
  check(within("nodeDl", "[data-banner='runtime-downloading'] [role='progressbar']")?.getAttribute("aria-valuenow") === "40" && within("nodeDl", ".plugin-row--skeleton"), "Runtime downloading: a banner shows the progress above the loading list");
  check(within("nodeFail", "[data-banner='runtime-failed']")?.textContent!.includes("all 3 download sources failed") && !within("nodeFail", ".plugin-row--skeleton"), "Runtime failed: the banner says why and the loading list is gone");
  check(within("nodeDisk", "[data-banner='runtime-failed']")?.textContent!.includes("os error 5") && within("nodeDisk", "[data-banner='runtime-failed'] .plugin-banner__title")?.textContent !== within("nodeFail", "[data-banner='runtime-failed'] .plugin-banner__title")?.textContent, "Runtime blocked on disk: its own title, not the network one, and the system's words stay visible");

  const guide = within("nodeFail", "[data-runtime-offline-guide]");
  const urls = [...(guide?.querySelectorAll<HTMLElement>("[data-runtime-archive-url]") ?? [])].map((el) => el.textContent?.trim());
  check(
    guide?.querySelector("[data-runtime-archive-file]")?.textContent === ipc.nodeArchive.fileName
      && urls.length === 3
      && urls.every((url, index) => url === ipc.nodeArchive.urls[index])
      && guide?.querySelector("[data-runtime-archive-sha256]")?.textContent === ipc.nodeArchive.sha256
      && guide?.querySelectorAll("[data-copy-runtime]").length === 5,
    "Runtime failed: shows the exact archive name, all 3 download URLs, SHA-256 and copy buttons",
  );

  await click(within("nodeFail", "[data-action='runtime-retry']"));
  await settle();
  check(ipc.calls.includes("retry-node"), "Retry asks Fuyu to look for the runtime again");

  ipc.pickedNodeArchive = "E:\\Downloads\\node-v22.15.0-win-x64.zip";
  ipc.importNodeError = { code: "pluginsV3.nodeImportWrongVersion", message: "wrong version", args: { expected: "26.13.1", found: "22.15.0" } };
  await click(within("nodeFail", "[data-action='runtime-import']"));
  await settle();
  const errorText = within("nodeFail", "[data-runtime-import-error]")?.textContent ?? "";
  check(
    ipc.calls.includes("import-node:E:\\Downloads\\node-v22.15.0-win-x64.zip")
      && errorText.includes("22.15.0")
      && errorText.includes("26.13.1")
      && errorText.includes(locale === "en" ? "Wrong Node.js version" : "版本不对"),
    "Import from file shows a clear localized error when the archive fails verification",
  );

  ipc.pickedNodeArchive = "E:\\Downloads\\node-v26.13.1-win-x64.zip";
  ipc.importNodeError = null;
  await click(within("nodeFail", "[data-action='runtime-import']"));
  await settle();
  check(
    ipc.calls.includes("import-node:E:\\Downloads\\node-v26.13.1-win-x64.zip") && !within("nodeFail", "[data-runtime-import-error]"),
    "Import from file succeeds with a valid archive and clears the error",
  );
  ipc.pickedNodeArchive = null;
}
