import { act } from "react";
import type { MarketInspectedPackage } from "@fuyu/plugin-services";
import type { SettingsPluginMarketText } from "../../../src/desktop/ui/i18n/sections/settings/pluginMarket";
import type { PluginMarketViewProps } from "../../../src/desktop/ui/windows/settings/PluginMarketView";

type MountResult = { stage: HTMLElement; unmount: () => Promise<void> };

export async function checkManualSignatureModals(args: {
  market: { inspected: MarketInspectedPackage | null };
  view: (key: string, title: string, props?: Partial<PluginMarketViewProps>) => Promise<MountResult>;
  modal: (selector: string) => Promise<HTMLElement>;
  text: SettingsPluginMarketText;
  check: (condition: unknown, message: string) => void;
}) {
  const { market, view, modal, text, check } = args;
  const officialBlocked: MarketInspectedPackage = {
    id: "@fuyu/tampered",
    version: "1.0.0",
    sha256: "f".repeat(64),
    signature: { status: "mismatch", role: null, keyId: null, officialScope: true, blocked: true, problems: ["digest mismatch"] },
    confirmation: {
      unreviewed: true,
      official: false,
      displayName: { "zh-CN": "官方插件", en: "Official plugin" },
      description: { "zh-CN": "篡改的官方包", en: "Tampered official package" },
      network: [],
      nodeApis: [],
      provides: [],
      replaces: [],
      slots: [],
    },
  };
  market.inspected = officialBlocked;
  const blockedMount = await view("file-official-blocked", "official-blocked", {
    openedPackage: { seq: 11, fileName: "fuyu-tampered.fuyu", base64: "AAAA" },
    onConsumePackage: () => undefined,
  });
  const blockedModal = await modal("[data-install-modal='@fuyu/tampered']");
  check(
    blockedModal.querySelector("[data-callout='official-bad-signature'][data-signature-status='mismatch']")
      && !blockedModal.querySelector("[data-action='confirm-install']")
      && !blockedModal.querySelector("[data-callout='manual']"),
    "An @fuyu/* package with a bad signature is blocked with an alert and no confirm button",
  );
  await blockedMount.unmount();

  const thirdPartyMismatch: MarketInspectedPackage = {
    id: "@third/tampered",
    version: "1.0.0",
    sha256: "e".repeat(64),
    signature: { status: "mismatch", role: null, keyId: null, officialScope: false, blocked: false, problems: ["unknown key"] },
    confirmation: {
      unreviewed: true,
      official: false,
      displayName: { "zh-CN": "第三方包", en: "Third-party package" },
      description: { "zh-CN": "签名不匹配的第三方包", en: "Third-party package with invalid signature" },
      network: [],
      nodeApis: [],
      provides: [],
      replaces: [],
      slots: [],
      signerChanged: true,
    },
  };
  market.inspected = thirdPartyMismatch;
  const mismatchMount = await view("file-mismatch", "third-party-mismatch", {
    openedPackage: { seq: 12, fileName: "third-tampered.fuyu", base64: "AAAA" },
    onConsumePackage: () => undefined,
  });
  const mismatchModal = await modal("[data-install-modal='@third/tampered']");
  check(
    mismatchModal.querySelector("[data-callout='unreviewed'][data-signature-status='mismatch']")
      && mismatchModal.querySelector("[data-action='confirm-install']")?.textContent === text.confirm.confirmFile,
    "A third-party package with a mismatched signature warns clearly and still lets the user install anyway",
  );
  check(
    mismatchModal.querySelector("[data-callout='signer-changed']")?.textContent?.includes(text.confirm.signerChangedTitle)
      && !blockedModal.querySelector("[data-callout='signer-changed']"),
    "A file signed differently from the installed copy says its earlier trust and permissions will be cleared",
  );
  check(
    mismatchModal.querySelector("[data-callout='restricted-preview']") && !mismatchModal.querySelector("[data-install-note]"),
    "A package that starts with limited access is not also described as able to do anything",
  );
  check(mismatchModal.querySelector("[data-callout='restricted-preview']")?.textContent?.includes(text.confirm.restricted.body), "The confirmation says the interface loads only after the plugin is trusted");
  const trustBox = mismatchModal.querySelector<HTMLInputElement>("[data-trust-install-toggle] input")!;
  await act(async () => trustBox.click());
  check(
    mismatchModal.querySelector("[data-install-note]")?.textContent === text.confirm.securityNote
      && mismatchModal.querySelector("[data-action='confirm-install']")?.textContent === text.confirm.restricted.confirmTrustInstall,
    "Choosing to trust it brings the full warning back and changes the button",
  );
  await act(async () => trustBox.click());
  check(!mismatchModal.querySelector("[data-install-note]"), "and taking the trust back hides the warning again");
  await mismatchMount.unmount();

  market.inspected = { ...thirdPartyMismatch, id: "@third/trusted", confirmation: { ...thirdPartyMismatch.confirmation, alreadyTrusted: true } };
  const trustedMount = await view("file-trusted", "third-party-trusted", {
    openedPackage: { seq: 14, fileName: "third-trusted.fuyu", base64: "AAAA" },
    onConsumePackage: () => undefined,
  });
  const trustedModal = await modal("[data-install-modal='@third/trusted']");
  check(
    trustedModal.querySelector("[data-install-note]")?.textContent === text.confirm.securityNote && !trustedModal.querySelector("[data-callout='restricted-preview']"),
    "Reinstalling a plugin the user already trusts keeps the full warning and does not claim limited access",
  );
  await trustedMount.unmount();

  const verifiedPackage: MarketInspectedPackage = {
    id: "@fuyu/verified-local",
    version: "1.2.0",
    sha256: "d".repeat(64),
    signature: { status: "verified-market", role: "market", keyId: "d5a27e09caa2594b", officialScope: true, blocked: false, problems: [] },
    confirmation: {
      unreviewed: false,
      official: true,
      displayName: { "zh-CN": "已验签官方包", en: "Verified official package" },
      description: { "zh-CN": "通过官方公钥验证", en: "Verified by pinned official key" },
      network: [],
      nodeApis: [],
      provides: [],
      replaces: [],
      slots: [],
    },
  };
  market.inspected = verifiedPackage;
  const verifiedMount = await view("file-verified", "official-verified", {
    openedPackage: { seq: 13, fileName: "fuyu-verified.fuyu", base64: "AAAA" },
    onConsumePackage: () => undefined,
  });
  const verifiedModal = await modal("[data-install-modal='@fuyu/verified-local']");
  check(
    verifiedModal.querySelector("[data-callout='signature-verified'][data-signature-status='verified-market']")
      && verifiedModal.textContent!.includes("d5a27e09caa2594b")
      && verifiedModal.querySelector("[data-action='confirm-install']")?.textContent === text.confirm.confirmInstall,
    "A package verified by the pinned official key shows the verified callout and key id with the standard install action",
  );
  await verifiedMount.unmount();
  market.inspected = null;
}
