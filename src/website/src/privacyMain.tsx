import { StrictMode, useState } from "react";
import { createRoot } from "react-dom/client";
import "./styles/tokens.css";
import "./styles/global.css";
import "./components/TopOrbitalNav.css";
import { PrivacyPage } from "./components/PrivacyPage";
import type { Lang } from "./data/siteData";
import { detectInitialLang, persistLang } from "./utils/sitePrefs";

function PrivacyApp() {
  const [lang, setLang] = useState<Lang>(detectInitialLang);

  const handleChangeLang = (next: Lang) => {
    persistLang(next);
    setLang(next);
  };

  return <PrivacyPage lang={lang} onChangeLang={handleChangeLang} />;
}

const rootEl = document.getElementById("root");
if (rootEl) {
  createRoot(rootEl).render(
    <StrictMode>
      <PrivacyApp />
    </StrictMode>,
  );
}
