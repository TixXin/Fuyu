import { useEffect, useState } from "react";
import { LoaderCircle } from "lucide-react";
import { useTranslation } from "../../i18n";

const SLOW_START_MS = 30_000;

export function PluginHostLoading({ text, starting }: { text: string; starting: boolean }) {
  const slowText = useTranslation().settings.pluginHost.startingSlow;
  const [slow, setSlow] = useState(false);
  useEffect(() => {
    if (!starting) return;
    const timer = window.setTimeout(() => setSlow(true), SLOW_START_MS);
    return () => {
      window.clearTimeout(timer);
      setSlow(false);
    };
  }, [starting]);
  return (
    <div className="plugin-page__summary" role={slow ? "status" : undefined} data-host-loading={slow ? "slow" : undefined}>
      <LoaderCircle className="plugin-spin" size={13} strokeWidth={2.2} aria-hidden="true" />
      {slow ? slowText : text}
    </div>
  );
}
