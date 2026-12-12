import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { I18nProvider } from "../../../src/desktop/ui/i18n";
import type { SyncStatus } from "../../../src/desktop/ui/features/sync/api";
import { SyncSetupGuide } from "../../../src/desktop/ui/features/sync/SyncSetupGuide";

export function renderGuideFixture(host: HTMLElement, status: SyncStatus) {
  createRoot(host).render(
    <StrictMode>
      <I18nProvider>
        <SyncSetupGuide
          status={{ ...status, phase: "off", backend: "off", folder: null, webdav: null, devices: [], lastSyncAt: null, error: null }}
          busy={false}
          method="folder"
          onMethod={() => {}}
          actionError={null}
          wantEncryption={false}
          onWantEncryption={() => {}}
          onChooseFolder={() => {}}
          onSaveWebdav={async () => false}
          onStopSync={() => {}}
        />
      </I18nProvider>
    </StrictMode>,
  );
}
