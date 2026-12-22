import { useEffect, useRef, useState, type ReactNode } from "react";
import { useTranslation } from "../../i18n";
import { isImeKey } from "../../lib/imeKey";
import { SettingsLinkButton } from "./SettingsLinkButton";
import "./SettingsInlineConfirm.css";

const LEAVE_GRACE_MS = 1_200;

export function SettingsInlineConfirm({
  children,
  confirmLabel,
  cancelLabel,
  hint,
  tone = "danger",
  disabled = false,
  onConfirm,
}: {
  children: ReactNode;
  confirmLabel?: string;
  cancelLabel?: string;
  hint?: string;
  tone?: "accent" | "danger";
  disabled?: boolean;
  onConfirm: () => void;
}) {
  const common = useTranslation().common;
  const [confirming, setConfirming] = useState(false);
  const group = useRef<HTMLSpanElement>(null);
  const trigger = useRef<HTMLButtonElement>(null);
  const canceled = useRef(false);
  const leaving = useRef(0);

  const cancel = () => {
    canceled.current = true;
    setConfirming(false);
  };

  useEffect(() => {
    if (confirming) group.current?.querySelector("button")?.focus({ preventScroll: true });
    else if (canceled.current) trigger.current?.focus({ preventScroll: true });
    canceled.current = false;
  }, [confirming]);

  useEffect(() => {
    if (!confirming) return;
    const outside = (event: PointerEvent) => {
      if (!(event.target instanceof Node && group.current?.contains(event.target))) setConfirming(false);
    };
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== "Escape" || isImeKey(event)) return;
      event.preventDefault();
      cancel();
    };
    document.addEventListener("pointerdown", outside, true);
    document.addEventListener("keydown", onKeyDown, true);
    return () => {
      document.removeEventListener("pointerdown", outside, true);
      document.removeEventListener("keydown", onKeyDown, true);
      window.clearTimeout(leaving.current);
    };
  }, [confirming]);

  const stay = () => window.clearTimeout(leaving.current);
  const leave = () => {
    stay();
    leaving.current = window.setTimeout(() => setConfirming(false), LEAVE_GRACE_MS);
  };

  if (!confirming) {
    return (
      <SettingsLinkButton ref={trigger} tone={tone} disabled={disabled} onClick={() => setConfirming(true)}>
        {children}
      </SettingsLinkButton>
    );
  }

  return (
    <span
      ref={group}
      className="settings-inline-confirm"
      role="group"
      aria-label={hint}
      onPointerEnter={stay}
      onPointerLeave={leave}
      onBlur={(event) => {
        if (event.relatedTarget && !(event.relatedTarget instanceof Node && event.currentTarget.contains(event.relatedTarget))) setConfirming(false);
      }}
    >
      <SettingsLinkButton onClick={cancel}>{cancelLabel ?? common.cancel}</SettingsLinkButton>
      <SettingsLinkButton
        tone="danger"
        onClick={() => {
          setConfirming(false);
          onConfirm();
        }}
      >
        {confirmLabel ?? common.confirm}
      </SettingsLinkButton>
    </span>
  );
}

export function SettingsConfirmBar({
  message,
  confirmLabel,
  cancelLabel,
  onConfirm,
  onCancel,
}: {
  message: string;
  confirmLabel?: string;
  cancelLabel?: string;
  onConfirm: () => void;
  onCancel: () => void;
}) {
  const common = useTranslation().common;

  return (
    <div className="settings-confirm-bar" role="alertdialog" aria-label={message}>
      <span className="settings-confirm-bar__text">{message}</span>
      <span className="settings-confirm-bar__actions">
        <SettingsLinkButton onClick={onCancel}>{cancelLabel ?? common.cancel}</SettingsLinkButton>
        <SettingsLinkButton tone="danger" onClick={onConfirm}>
          {confirmLabel ?? common.confirm}
        </SettingsLinkButton>
      </span>
    </div>
  );
}
