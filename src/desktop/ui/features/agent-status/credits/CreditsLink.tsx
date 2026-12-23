import { useState } from "react";
import { Check, Copy, ExternalLink } from "lucide-react";
import { useFlash } from "../../../components/settings/useFlash";
import { useTranslation } from "../../../i18n";
import type { WorkbuddyEdition } from "../../../lib/agent-usage/types";
import { openWorkbuddyUsagePage, WORKBUDDY_USAGE_PAGES } from "./api";
import "./CreditsLink.css";

type CreditsLinkProps = { edition: WorkbuddyEdition; inCard?: boolean; named?: boolean };

export function CreditsLink({ edition, inCard = false, named = false }: CreditsLinkProps) {
  const text = useTranslation().agent.usage;
  const [failed, setFailed] = useState(false);
  const [copied, flashCopied] = useFlash<boolean>();
  const url = WORKBUDDY_USAGE_PAGES[edition];

  const open = () => void openWorkbuddyUsagePage(edition).catch((error: unknown) => {
    console.error("Failed to open the WorkBuddy usage page", error);
    setFailed(true);
  });
  const copy = () => void navigator.clipboard.writeText(url).then(
    () => flashCopied(true),
    (error: unknown) => console.error("Failed to copy the WorkBuddy usage page address", error),
  );

  const idle = named ? text.viewCreditsOf[edition] : text.viewCredits;
  const label = copied ? text.creditsLinkCopied : failed ? (inCard ? text.creditsOpenFailed : text.copyCreditsLink) : idle;
  const Icon = copied ? Check : failed ? Copy : ExternalLink;

  return (
    <button
      type="button"
      className={`agent-credits-link${inCard ? " agent-credits-link--card" : ""}`}
      data-window-drag="false"
      data-edition={edition}
      title={failed ? `${text.creditsOpenFailed} ${url}` : text.viewCreditsHint(new URL(url).host)}
      onClick={(event) => {
        event.stopPropagation();
        if (failed) copy();
        else open();
      }}
    >
      <span aria-live="polite">{label}</span>
      <Icon size={11} strokeWidth={2.2} aria-hidden="true" />
    </button>
  );
}
