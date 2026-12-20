import { useEffect, useState } from "react";
import { SettingsLinkButton } from "./SettingsLinkButton";
import { SettingsRow } from "./SettingsRow";
import { useTranslation } from "../../i18n";
import { restartIsland } from "../../lib/settings-backup/api";
import {
  openSystemPermission,
  requestSystemPermission,
  type SystemPermission,
  type SystemPermissionKind,
} from "../../lib/system-permissions/api";
import { permissionRowPhase } from "../../lib/system-permissions/rowState.ts";
import {
  clearPermissionRecheck,
  loadPermissionRechecks,
  markPermissionRecheck,
} from "../../lib/system-permissions/storage.ts";

export function PermissionRows({ permissions, onAsked }: { permissions: SystemPermission[]; onAsked: () => void }) {
  const text = useTranslation().settings.permissions;
  const [asked, setAsked] = useState<ReadonlySet<SystemPermissionKind>>(new Set());
  const [recheck, setRecheck] = useState<ReadonlySet<SystemPermissionKind>>(() => loadPermissionRechecks());

  useEffect(() => {
    const grantedToClear = permissions.filter((item) => item.granted && recheck.has(item.kind));
    if (grantedToClear.length === 0) return;
    let next = recheck;
    for (const item of grantedToClear) next = clearPermissionRecheck(item.kind);
    setRecheck(next);
  }, [permissions, recheck]);

  const ask = (kind: SystemPermissionKind) => {
    setAsked((current) => new Set([...current, kind]));
    void requestSystemPermission(kind)
      .catch((error: unknown) => console.error("Failed to ask for the permission", error))
      .finally(onAsked);
  };

  const openAgain = (kind: SystemPermissionKind) => {
    if (kind === "screenRecording") {
      setAsked((current) => new Set([...current, kind]));
    }
    void openSystemPermission(kind)
      .catch((error: unknown) => console.error("Failed to open the permission settings", error))
      .finally(onAsked);
  };

  const restart = (kind: SystemPermissionKind) => {
    setRecheck(markPermissionRecheck(kind));
    void restartIsland().catch((error: unknown) => console.error(error));
  };

  return (
    <>
      {permissions.map((permission) => {
        const { kind } = permission;
        const phase = permissionRowPhase(permission, asked, recheck);
        const description =
          phase === "granted"
            ? text.granted
            : phase === "restartNeeded"
              ? text.restartNeeded
              : phase === "stale"
                ? (kind === "screenRecording" ? text.staleScreenRecording : text.staleAccessibility)
                : text.missing;
        const control =
          phase === "granted" ? null : phase === "restartNeeded" ? (
            <SettingsLinkButton onClick={() => restart(kind)}>{text.restart}</SettingsLinkButton>
          ) : phase === "stale" ? (
            <SettingsLinkButton onClick={() => openAgain(kind)}>{text.openAgain}</SettingsLinkButton>
          ) : (
            <SettingsLinkButton onClick={() => ask(kind)}>{text.allow}</SettingsLinkButton>
          );
        return (
          <SettingsRow
            key={kind}
            title={text.kinds[kind].title}
            hint={text.kinds[kind].description}
            description={description}
            control={control}
          />
        );
      })}
    </>
  );
}
