import { useEffect, useRef, useState } from "react";
import { Check, Copy } from "lucide-react";
import { useErrorText, useTranslation } from "../../i18n";
import { getPluginHostNodeArchive, importPluginHostNode, pickNodeArchiveFile, type HostNodeArchiveGuide } from "../../features/plugin-kernel/api";

export function useRuntimeOfflineImport(active: boolean, onImported?: () => void) {
  const text = useTranslation().settings.pluginHost.page.banners.runtimeOffline;
  const errorText = useErrorText();
  const [archive, setArchive] = useState<HostNodeArchiveGuide | null>(null);
  const [importing, setImporting] = useState(false);
  const [importError, setImportError] = useState<string | null>(null);

  useEffect(() => {
    if (!active) return;
    let cancelled = false;
    void getPluginHostNodeArchive()
      .then((guide) => {
        if (!cancelled) setArchive(guide);
      })
      .catch(() => {
        if (!cancelled) setArchive(null);
      });
    return () => {
      cancelled = true;
    };
  }, [active]);

  const pickAndImport = async () => {
    if (importing) return;
    setImportError(null);
    let path: string | null = null;
    try {
      path = await pickNodeArchiveFile(text.pickerTitle);
    } catch (failure) {
      setImportError(errorText(failure));
      return;
    }
    if (!path) return;
    setImporting(true);
    try {
      await importPluginHostNode(path);
      setImportError(null);
      onImported?.();
    } catch (failure) {
      setImportError(errorText(failure));
    } finally {
      setImporting(false);
    }
  };

  return { archive, importing, importError, pickAndImport };
}

export function RuntimeOfflineGuide({ archive, importError }: { archive: HostNodeArchiveGuide | null; importError: string | null }) {
  const text = useTranslation().settings.pluginHost.page.banners.runtimeOffline;
  const [copiedKey, setCopiedKey] = useState<string | null>(null);
  const timerRef = useRef<number | null>(null);

  useEffect(() => {
    return () => {
      if (timerRef.current !== null) window.clearTimeout(timerRef.current);
    };
  }, []);

  const copy = (key: string, value: string) => {
    void navigator.clipboard
      ?.writeText(value)
      .then(() => {
        setCopiedKey(key);
        if (timerRef.current !== null) window.clearTimeout(timerRef.current);
        timerRef.current = window.setTimeout(() => setCopiedKey(null), 1600);
      })
      .catch(() => undefined);
  };

  if (!archive && !importError) return null;

  return (
    <div className="plugin-banner__offline-wrap">
      {importError ? (
        <p className="plugin-banner__import-error" role="alert" data-runtime-import-error>
          {importError}
        </p>
      ) : null}
      {archive ? (
        <div className="plugin-banner__offline" data-runtime-offline-guide>
          <p className="plugin-banner__offline-intro">{text.intro}</p>
          <dl className="plugin-banner__offline-list">
            <div className="plugin-banner__offline-row">
              <dt>{text.fileLabel}</dt>
              <dd className="plugin-banner__offline-value">
                <code data-runtime-archive-file>{archive.fileName}</code>
                <button
                  className="plugin-btn plugin-btn--sm plugin-btn--ghost"
                  type="button"
                  data-copy-runtime="file"
                  onClick={() => copy("file", archive.fileName)}
                >
                  {copiedKey === "file" ? <Check size={12} strokeWidth={2.2} aria-hidden="true" /> : <Copy size={12} strokeWidth={2.2} aria-hidden="true" />}
                  {copiedKey === "file" ? text.copied : text.copy}
                </button>
              </dd>
            </div>
            <div className="plugin-banner__offline-row">
              <dt>{text.urlsLabel}</dt>
              <dd className="plugin-banner__offline-urls">
                {archive.urls.map((url, index) => {
                  const key = `url-${index}`;
                  return (
                    <div key={url} className="plugin-banner__offline-value">
                      <code data-runtime-archive-url={index}>{url}</code>
                      <button
                        className="plugin-btn plugin-btn--sm plugin-btn--ghost"
                        type="button"
                        data-copy-runtime={key}
                        onClick={() => copy(key, url)}
                      >
                        {copiedKey === key ? <Check size={12} strokeWidth={2.2} aria-hidden="true" /> : <Copy size={12} strokeWidth={2.2} aria-hidden="true" />}
                        {copiedKey === key ? text.copied : text.copy}
                      </button>
                    </div>
                  );
                })}
              </dd>
            </div>
            <div className="plugin-banner__offline-row">
              <dt>{text.sha256Label}</dt>
              <dd className="plugin-banner__offline-value">
                <code data-runtime-archive-sha256>{archive.sha256}</code>
                <button
                  className="plugin-btn plugin-btn--sm plugin-btn--ghost"
                  type="button"
                  data-copy-runtime="sha256"
                  onClick={() => copy("sha256", archive.sha256)}
                >
                  {copiedKey === "sha256" ? <Check size={12} strokeWidth={2.2} aria-hidden="true" /> : <Copy size={12} strokeWidth={2.2} aria-hidden="true" />}
                  {copiedKey === "sha256" ? text.copied : text.copy}
                </button>
              </dd>
            </div>
          </dl>
        </div>
      ) : null}
    </div>
  );
}
