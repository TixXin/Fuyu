import type { ReactNode, RefObject } from "react";
import { ChevronLeft } from "lucide-react";
import type { SettingsCategory } from "../categories";
import { pageWidthOf } from "../pageWidth";

export function PageDetail({ category, title, hint, back, action, tabs, note, panel, children }: {
  category: SettingsCategory;
  title: string;
  hint?: string;
  back?: { label: string; title: string; onBack: () => void };
  action?: ReactNode;
  tabs?: ReactNode;
  note?: ReactNode;
  panel: RefObject<HTMLDivElement | null>;
  children: ReactNode;
}) {
  return (
    <section className="isf-detail" data-page-width={pageWidthOf(category)}>
      <header className="isf-detail__head" data-tauri-drag-region>
        <div className="isf-detail__titles" data-tauri-drag-region>
          <div className="settings-page__crumb" data-tauri-drag-region>
            {back && (
              <>
                <button className="settings-page__crumb-back" type="button" title={back.title} onClick={back.onBack}>
                  <ChevronLeft size={18} strokeWidth={2} aria-hidden="true" />
                  <span>{back.label}</span>
                </button>
                <span className="settings-page__crumb-sep" aria-hidden="true">/</span>
              </>
            )}
            <h1 className="settings-page__title" data-tauri-drag-region>{title}</h1>
          </div>
          {hint && <p className="isf-detail__hint">{hint}</p>}
        </div>
        {action ? <div className="settings-page__actions">{action}</div> : null}
      </header>
      {tabs}
      {note}
      <div className="editor-panel isf-panel" key={category} ref={panel}>
        {children}
      </div>
    </section>
  );
}
