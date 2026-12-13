import { useTranslation } from "../../i18n";
import type { RemoteResult } from "./api";
import { remoteErrorText } from "./brokenLink.ts";

export function RemoteResultLines({ results }: { results: RemoteResult[] | undefined }) {
  const text = useTranslation().settings.agent;
  return <>{results?.map(({ host, error }) => <span key={host}><br />{text.remoteResult(host, remoteErrorText(error, text.replyMarker.fileGone))}</span>)}</>;
}
