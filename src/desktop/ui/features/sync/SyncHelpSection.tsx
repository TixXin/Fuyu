import { Cloud, FolderSync, Globe, HardDrive, KeyRound, Server, Share2 } from "lucide-react";
import { SettingsAdvanced } from "../../components/settings/SettingsAdvanced";
import { SettingsFootnote } from "../../components/settings/SettingsFootnote";
import { SettingsGroup } from "../../components/settings/SettingsGroup";
import { SettingsRow } from "../../components/settings/SettingsRow";
import { useTranslation } from "../../i18n";
import type { SyncBackendId } from "./syncBackends";

export function SyncHelpSection({ method }: { method: SyncBackendId | "off" }) {
  const text = useTranslation().sync.help;
  const guides = [
    { key: "nutstoreWebdav", method: "webdav", icon: KeyRound, copy: text.items.nutstoreWebdav },
    { key: "nextcloudWebdav", method: "webdav", icon: Globe, copy: text.items.nextcloudWebdav },
    { key: "synologyWebdav", method: "webdav", icon: Server, copy: text.items.synologyWebdav },
    { key: "cloudDrive", method: "folder", icon: Cloud, copy: text.items.cloudDrive },
    { key: "nutstore", method: "folder", icon: FolderSync, copy: text.items.nutstore },
    { key: "syncthing", method: "folder", icon: Share2, copy: text.items.syncthing },
    { key: "nas", method: "folder", icon: HardDrive, copy: text.items.nas },
  ] as const;

  const shown = guides.filter((guide) => guide.method === method);
  if (shown.length === 0) return null;

  return (
    <SettingsGroup footer={<SettingsFootnote text={text.footnote} />}>
      <SettingsAdvanced label={text.groupTitle}>
        {shown.map(({ key, icon: Icon, copy }) => (
          <SettingsRow
            key={key}
            searchable={false}
            title={
              <span className="sync-help__title">
                <Icon size={15} strokeWidth={1.8} aria-hidden="true" />
                <span>{copy.title}</span>
              </span>
            }
            description={copy.description}
          />
        ))}
      </SettingsAdvanced>
    </SettingsGroup>
  );
}
