import { useEffect } from "react";
import { ArrowLeft, ArrowUpRight, Lock, MessageSquare, ShieldCheck } from "lucide-react";
import { FuyuAppIcon } from "./JellyfishAvatar";
import type { Lang } from "../data/siteData";
import { PRIVACY_EN } from "../data/privacyEn";
import { PRIVACY_ZH } from "../data/privacyZh";
import type { PrivacyTableRow } from "../data/privacyTypes";
import { syncPrivacyMeta } from "../utils/sitePrefs";
import "./PrivacyPage.css";

interface PrivacyPageProps {
  lang: Lang;
  onChangeLang: (lang: Lang) => void;
}

const GITHUB_REPO_URL = "https://github.com/TixXin/fuyu";
const GITHUB_ISSUES_URL = "https://github.com/TixXin/fuyu/issues";
const APPLE_EULA_URL = "https://www.apple.com/legal/internet-services/itunes/dev/stdeula/";

function MetadataTable({
  heading,
  headers,
  rows,
}: {
  heading: string;
  headers: [string, string, string];
  rows: PrivacyTableRow[];
}) {
  return (
    <div className="pp-table-block">
      <h3 className="pp-subhead">{heading}</h3>
      <div className="pp-table-scroll">
        <table className="pp-table">
          <thead>
            <tr>
              <th>{headers[0]}</th>
              <th>{headers[1]}</th>
              <th>{headers[2]}</th>
            </tr>
          </thead>
          <tbody>
            {rows.map((row) => (
              <tr key={row.item}>
                <td className="pp-cell-item">{row.item}</td>
                <td>{row.scope}</td>
                <td>{row.retention}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </div>
  );
}

export function PrivacyPage({ lang, onChangeLang }: PrivacyPageProps) {
  const copy = lang === "zh" ? PRIVACY_ZH : PRIVACY_EN;
  const nextLang: Lang = lang === "zh" ? "en" : "zh";
  const homeHref = lang === "zh" ? "/?lang=zh" : "/?lang=en";
  const sections = copy.sections;

  useEffect(() => {
    syncPrivacyMeta(lang, copy.pageTitle, copy.metaDescription);
  }, [lang, copy.pageTitle, copy.metaDescription]);

  const tocItems = [
    { id: sections.e2ee.id, label: sections.e2ee.title },
    { id: sections.server.id, label: sections.server.title },
    { id: sections.permissions.id, label: sections.permissions.title },
    { id: sections.tracking.id, label: sections.tracking.title },
    { id: sections.storageAndDeletion.id, label: sections.storageAndDeletion.title },
    { id: sections.licenseAndContact.id, label: sections.licenseAndContact.title },
  ];

  const handleSwitchLang = (target: Lang) => {
    onChangeLang(target);
    if (typeof window !== "undefined") {
      const url = new URL(window.location.href);
      url.searchParams.set("lang", target);
      window.history.replaceState(null, "", url.toString());
    }
  };

  return (
    <div className="site-shell pp-shell">
      <header className="keynote-nav">
        <div className="keynote-nav-inner pp-nav-inner">
          <a href={homeHref} className="kn-brand">
            <FuyuAppIcon size={24} />
            <span>{lang === "zh" ? "浮屿" : "Fuyu"}</span>
          </a>

          <div className="pp-nav-actions">
            <a href={homeHref} className="kn-ghost-btn pp-nav-link">
              <ArrowLeft size={13} />
              <span>{copy.navHome}</span>
            </a>

            <a
              href={GITHUB_REPO_URL}
              target="_blank"
              rel="noreferrer"
              className="kn-ghost-btn pp-nav-link pp-hide-xs"
            >
              <span>{copy.navGithub}</span>
              <ArrowUpRight size={13} />
            </a>

            <a
              href={`?lang=${nextLang}`}
              className="kn-ghost-btn mono pp-lang-btn"
              onClick={(event) => {
                event.preventDefault();
                handleSwitchLang(nextLang);
              }}
            >
              {copy.switchLangLabel}
            </a>
          </div>
        </div>
      </header>

      <main className="pp-main">
        <div className="pp-container">
          <section className="pp-hero">
            <span className="chapter-eyebrow">{copy.eyebrow}</span>
            <h1 className="pp-title">{copy.title}</h1>
            <p className="pp-subtitle">{copy.subtitle}</p>

            <div className="pp-meta-strip">
              <div className="pp-meta-chip">
                <span className="pp-meta-label">{copy.updatedLabel}</span>
                <strong className="mono">{copy.updatedDate}</strong>
              </div>
              <div className="pp-meta-chip">
                <span className="pp-meta-label">{copy.appliesLabel}</span>
                <strong>{copy.appliesValue}</strong>
              </div>
            </div>

            <div className="pp-highlights">
              {copy.highlights.map((item) => (
                <div key={item.label} className="pp-highlight-card">
                  <span className="pp-highlight-label">{item.label}</span>
                  <p className="pp-highlight-value">{item.value}</p>
                </div>
              ))}
            </div>
          </section>

          <nav className="pp-toc" aria-label={copy.tocTitle}>
            <span className="pp-toc-label">{copy.tocTitle}</span>
            <div className="pp-toc-links">
              {tocItems.map((item) => (
                <a key={item.id} href={`#${item.id}`} className="pp-toc-link">
                  {item.label}
                </a>
              ))}
            </div>
          </nav>

          <article className="pp-article">
            <section id={sections.e2ee.id} className="pp-section">
              <h2 className="pp-section-title">
                <Lock size={19} className="pp-title-icon" />
                <span>{sections.e2ee.title}</span>
              </h2>
              <p className="pp-paragraph">{sections.e2ee.intro}</p>
              <ul className="pp-list">
                {sections.e2ee.bullets.map((line) => (
                  <li key={line}>{line}</li>
                ))}
              </ul>
            </section>

            <section id={sections.server.id} className="pp-section">
              <h2 className="pp-section-title">{sections.server.title}</h2>
              <p className="pp-paragraph">{sections.server.intro}</p>

              <div className="pp-callout">
                <ShieldCheck size={18} className="pp-callout-icon" />
                <div>
                  <strong>{sections.server.neverSeesTitle}</strong>
                  <p>{sections.server.neverSeesBody}</p>
                </div>
              </div>

              <MetadataTable
                heading={sections.server.relayHeading}
                headers={sections.server.headers}
                rows={sections.server.relayRows}
              />

              <MetadataTable
                heading={sections.server.pushHeading}
                headers={sections.server.headers}
                rows={sections.server.pushRows}
              />

              <MetadataTable
                heading={sections.server.modesHeading}
                headers={sections.server.modesHeaders}
                rows={sections.server.modesRows}
              />

              <p className="pp-note">{sections.server.proxyNote}</p>
            </section>

            <section id={sections.permissions.id} className="pp-section">
              <h2 className="pp-section-title">{sections.permissions.title}</h2>
              <p className="pp-paragraph">{sections.permissions.intro}</p>
              <div className="pp-perm-grid">
                {sections.permissions.items.map((perm) => (
                  <div key={perm.name} className="pp-perm-card">
                    <div className="pp-perm-head">
                      <h3>{perm.name}</h3>
                      <span className="mono pp-perm-tag">{perm.platform}</span>
                    </div>
                    <p className="pp-perm-usage">{perm.usage}</p>
                    <p className="pp-perm-note">{perm.note}</p>
                  </div>
                ))}
              </div>
            </section>

            <section id={sections.tracking.id} className="pp-section">
              <h2 className="pp-section-title">{sections.tracking.title}</h2>
              <p className="pp-paragraph">{sections.tracking.intro}</p>
              <ul className="pp-list">
                {sections.tracking.bullets.map((line) => (
                  <li key={line}>{line}</li>
                ))}
              </ul>
            </section>

            <section id={sections.storageAndDeletion.id} className="pp-section">
              <h2 className="pp-section-title">{sections.storageAndDeletion.title}</h2>
              <div className="pp-panel">
                <h3 className="pp-subhead">{sections.storageAndDeletion.localTitle}</h3>
                <p className="pp-paragraph">{sections.storageAndDeletion.localBody}</p>
              </div>

              <h3 className="pp-subhead">{sections.storageAndDeletion.deleteTitle}</h3>
              <ol className="pp-steps">
                {sections.storageAndDeletion.steps.map((step) => (
                  <li key={step.title} className="pp-step-item">
                    <strong>{step.title}</strong>
                    <p>{step.detail}</p>
                  </li>
                ))}
              </ol>
            </section>

            <section id={sections.licenseAndContact.id} className="pp-section">
              <h2 className="pp-section-title">{sections.licenseAndContact.title}</h2>

              <div className="pp-panel">
                <h3 className="pp-subhead">{sections.licenseAndContact.termsTitle}</h3>
                <p className="pp-paragraph">{sections.licenseAndContact.termsBody}</p>
                <a
                  href={APPLE_EULA_URL}
                  target="_blank"
                  rel="noreferrer"
                  className="pp-inline-link"
                >
                  <span>{sections.licenseAndContact.appleEulaLabel}</span>
                  <ArrowUpRight size={14} />
                </a>
              </div>

              <div className="pp-panel">
                <h3 className="pp-subhead">{sections.licenseAndContact.changesTitle}</h3>
                <p className="pp-paragraph">{sections.licenseAndContact.changesBody}</p>
              </div>

              <div className="pp-contact-card">
                <div className="pp-contact-copy">
                  <h3 className="pp-subhead">
                    <MessageSquare size={16} className="pp-title-icon" />
                    <span>{sections.licenseAndContact.contactTitle}</span>
                  </h3>
                  <p className="pp-paragraph">{sections.licenseAndContact.contactBody}</p>
                </div>
                <div className="pp-contact-actions">
                  <a
                    href={GITHUB_ISSUES_URL}
                    target="_blank"
                    rel="noreferrer"
                    className="btn btn-solid"
                  >
                    <span>{sections.licenseAndContact.issueButton}</span>
                    <ArrowUpRight size={15} />
                  </a>
                  <a
                    href={GITHUB_REPO_URL}
                    target="_blank"
                    rel="noreferrer"
                    className="btn btn-outline"
                  >
                    <span>{sections.licenseAndContact.repoButton}</span>
                    <ArrowUpRight size={15} />
                  </a>
                </div>
              </div>
            </section>
          </article>
        </div>
      </main>

      <footer className="keynote-footer pp-footer">
        <div className="pp-container pp-footer-inner">
          <div className="pp-footer-top">
            <div className="pp-footer-brand">
              <FuyuAppIcon size={20} />
              <span>{copy.footerBrand}</span>
            </div>
            <div className="pp-footer-links">
              <a href={homeHref}>{copy.footerBackHome}</a>
              <a href={GITHUB_ISSUES_URL} target="_blank" rel="noreferrer">
                GitHub Issues <ArrowUpRight size={12} />
              </a>
              <a
                href={`?lang=${nextLang}`}
                onClick={(event) => {
                  event.preventDefault();
                  handleSwitchLang(nextLang);
                }}
              >
                {copy.switchLangLabel}
              </a>
            </div>
          </div>
          <p className="pp-footer-lineage">{copy.footerLineage}</p>
        </div>
      </footer>
    </div>
  );
}
