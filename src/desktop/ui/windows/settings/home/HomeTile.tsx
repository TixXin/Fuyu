import type { ReactNode } from "react";
import type { LucideIcon } from "lucide-react";

export function HomeTile({ icon: Icon, label, labelFor, title, children }: { icon: LucideIcon; label: string; labelFor?: string; title?: string; children: ReactNode }) {
  const name = <><Icon size={15} strokeWidth={1.9} aria-hidden="true" />{label}</>;
  return (
    <div className="settings-overview__tile" title={title}>
      {labelFor ? <label className="settings-overview__tile-label" htmlFor={labelFor}>{name}</label> : <span className="settings-overview__tile-label">{name}</span>}
      {children}
    </div>
  );
}
