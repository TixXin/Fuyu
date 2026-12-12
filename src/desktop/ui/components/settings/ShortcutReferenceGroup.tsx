import type { ReactNode } from "react";
import { SettingsGroup } from "./SettingsGroup";
import { SettingsRow } from "./SettingsRow";
import { ShortcutKeys } from "../../components/controls/ShortcutKeys";
import { ShortcutProblemLine } from "../../components/controls/ShortcutProblemLine";
import { keyText } from "../../lib/shortcut/shortcut";

export type ShortcutReferenceRow = readonly [string, string] | readonly [string, string, string | null | undefined];

export function ShortcutReferenceGroup({ title, rows, footer, action }: { title: string; rows: readonly ShortcutReferenceRow[]; footer?: string; action?: ReactNode }) {
  return (
    <SettingsGroup title={title} footer={footer} action={action}>
      {rows.map(([label, keys, problem]) => (
        <SettingsRow key={label} title={label} control={<ShortcutKeys label={keyText(keys)} />}>
          {problem ? <ShortcutProblemLine message={problem} /> : null}
        </SettingsRow>
      ))}
    </SettingsGroup>
  );
}
