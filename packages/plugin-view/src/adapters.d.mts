import type { ViewAdaptWarning } from "./capabilities.mjs";
import type { ViewDocument, ViewSafetyLevel, ViewText } from "./protocol.mjs";

export type LegacyCommandTone = "default" | "success" | "warning" | "danger" | "info";
export type LegacyCardTone = "neutral" | "accent" | "success" | "warning" | "danger";

export interface LegacyCommandViewAction {
  readonly id: string;
  readonly title: ViewText;
  readonly icon?: string | { readonly image: string };
  readonly shortcut?: string;
  readonly primary?: boolean;
  readonly style?: "default" | "destructive";
  readonly confirm?: { readonly title: ViewText; readonly message?: ViewText };
  readonly copy?: string;
  readonly openUrl?: string;
}

export type LegacyCommandView = Record<string, unknown> & {
  readonly type: "list" | "grid" | "detail" | "form";
  readonly navigationTitle?: ViewText;
};

export type LegacyMobileCard =
  | {
      readonly kind: "status";
      readonly title?: string;
      readonly value: string;
      readonly caption?: string;
      readonly icon?: string;
      readonly tone?: LegacyCardTone;
      readonly staleAfterMs?: number;
    }
  | {
      readonly kind: "list";
      readonly title?: string;
      readonly items: readonly {
        readonly id: string;
        readonly title: string;
        readonly caption?: string;
        readonly icon?: string;
        readonly action?: { readonly method: string; readonly label: string };
      }[];
      readonly staleAfterMs?: number;
    }
  | {
      readonly kind: "controls";
      readonly title?: string;
      readonly controls: readonly (
        | { readonly kind: "button"; readonly id: string; readonly label: string; readonly method: string }
        | { readonly kind: "toggle"; readonly id: string; readonly label: string; readonly method: string; readonly value: boolean }
        | { readonly kind: "slider"; readonly id: string; readonly label: string; readonly method: string; readonly value: number; readonly min: number; readonly max: number; readonly step?: number }
      )[];
      readonly staleAfterMs?: number;
    };

export type LegacyTrayCard =
  | {
      readonly kind: "status";
      readonly title?: string;
      readonly value: string;
      readonly caption?: string;
      readonly tone?: LegacyCardTone;
    }
  | {
      readonly kind: "list";
      readonly title?: string;
      readonly items: readonly {
        readonly id: string;
        readonly title: string;
        readonly caption?: string;
        readonly action?: { readonly command: string; readonly label: string };
      }[];
    }
  | {
      readonly kind: "controls";
      readonly title?: string;
      readonly controls: readonly { readonly id: string; readonly label: string; readonly command: string }[];
    };

/** Converts a legacy `commands.view` payload (`list`/`grid`/`detail`/`form`) into a `fuyu-view/v1` document. */
export declare function fromCommandView(
  legacyView: LegacyCommandView,
  options?: { readonly id?: string; readonly title?: ViewText },
): ViewDocument;

/** Converts a `fuyu-view/v1` document into a legacy `CommandView`, reporting any compatibility downgrades. */
export declare function toCommandView(
  viewDoc: ViewDocument,
  options?: { readonly locale?: string },
): { readonly view: LegacyCommandView; readonly warnings: readonly ViewAdaptWarning[] };

/** Converts a legacy `fuyu.mobile/v1` card (`status`/`list`/`controls`) into a `fuyu-view/v1` document. */
export declare function fromMobileCard(
  legacyCard: LegacyMobileCard,
  options?: { readonly id?: string; readonly title?: ViewText; readonly safetyLevel?: ViewSafetyLevel },
): ViewDocument;

/** Adapts and converts a `fuyu-view/v1` document into a legacy `fuyu.mobile/v1` card in the requested locale. */
export declare function toMobileCard(
  viewDoc: ViewDocument,
  locale?: string,
): { readonly card: LegacyMobileCard; readonly warnings: readonly ViewAdaptWarning[] };

/** Converts a legacy `tray-menu.card/v1` card into a `fuyu-view/v1` document. */
export declare function fromTrayCard(
  legacyCard: LegacyTrayCard,
  options?: { readonly id?: string; readonly title?: ViewText },
): ViewDocument;

/** Adapts and converts a `fuyu-view/v1` document into a legacy `tray-menu.card/v1` card in the requested locale. */
export declare function toTrayCard(
  viewDoc: ViewDocument,
  locale?: string,
): { readonly card: LegacyTrayCard; readonly warnings: readonly ViewAdaptWarning[] };
