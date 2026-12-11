import type { ViewMetadataEntry } from "@fuyu/plugin-services";
import { Markdown } from "../../../components/markdown/Markdown";
import { openExternalUrl } from "../api.ts";
import { ViewIcon } from "./ViewIcon";
import { isWebLink, textOf, type ViewLocale } from "./viewModel.ts";

type Props = {
  markdown?: string;
  metadata?: ViewMetadataEntry[];
  plugin: string;
  locale: ViewLocale;
};

const openLink = (href: string) => {
  if (isWebLink(href)) void openExternalUrl(href).catch(() => undefined);
};

export function ViewDetailBody({ markdown, metadata, plugin, locale }: Props) {
  return (
    <div className="search-view__detail">
      {markdown ? <Markdown className="search-view__markdown" text={markdown} onOpenLink={openLink} /> : null}
      {metadata && metadata.length > 0 && (
        <dl className="search-view__meta">
          {metadata.map((entry, index) => {
            if ("separator" in entry) return <hr key={index} className="search-view__meta-separator" />;
            return (
              <div key={index} className="search-view__meta-row">
                <dt className="search-view__meta-label">{textOf(entry.label, locale)}</dt>
                <dd className="search-view__meta-value">
                  {entry.icon && <ViewIcon icon={entry.icon} plugin={plugin} />}
                  {entry.text !== undefined && <span className="search-view__meta-text">{textOf(entry.text, locale)}</span>}
                  {entry.link && (
                    <a
                      className="search-view__meta-link"
                      href={entry.link.url}
                      onClick={(event) => {
                        event.preventDefault();
                        openLink(entry.link!.url);
                      }}
                    >
                      {textOf(entry.link.text, locale) || entry.link.url}
                    </a>
                  )}
                  {entry.tags?.map((tag, tagIndex) => (
                    <span key={tagIndex} className={`search-view__tag search-view__tone--${tag.tone ?? "default"}`}>
                      {textOf(tag.text, locale)}
                    </span>
                  ))}
                </dd>
              </div>
            );
          })}
        </dl>
      )}
    </div>
  );
}
