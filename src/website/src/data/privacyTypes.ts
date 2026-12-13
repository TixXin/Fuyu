export interface PrivacyFactItem {
  label: string;
  value: string;
}

export interface PrivacyTableRow {
  item: string;
  scope: string;
  retention: string;
}

export interface PrivacyPermissionItem {
  name: string;
  platform: string;
  usage: string;
  note: string;
}

export interface PrivacyStepItem {
  title: string;
  detail: string;
}

export interface PrivacyContent {
  pageTitle: string;
  metaDescription: string;
  eyebrow: string;
  title: string;
  subtitle: string;
  updatedLabel: string;
  updatedDate: string;
  appliesLabel: string;
  appliesValue: string;
  navHome: string;
  navGithub: string;
  switchLangLabel: string;
  highlights: PrivacyFactItem[];
  tocTitle: string;
  sections: {
    e2ee: {
      id: string;
      title: string;
      intro: string;
      bullets: string[];
    };
    server: {
      id: string;
      title: string;
      intro: string;
      neverSeesTitle: string;
      neverSeesBody: string;
      headers: [string, string, string];
      relayHeading: string;
      relayRows: PrivacyTableRow[];
      pushHeading: string;
      pushRows: PrivacyTableRow[];
      modesHeading: string;
      modesHeaders: [string, string, string];
      modesRows: PrivacyTableRow[];
      proxyNote: string;
    };
    permissions: {
      id: string;
      title: string;
      intro: string;
      items: PrivacyPermissionItem[];
    };
    tracking: {
      id: string;
      title: string;
      intro: string;
      bullets: string[];
    };
    storageAndDeletion: {
      id: string;
      title: string;
      localTitle: string;
      localBody: string;
      deleteTitle: string;
      steps: PrivacyStepItem[];
    };
    licenseAndContact: {
      id: string;
      title: string;
      termsTitle: string;
      termsBody: string;
      appleEulaLabel: string;
      changesTitle: string;
      changesBody: string;
      contactTitle: string;
      contactBody: string;
      issueButton: string;
      repoButton: string;
    };
  };
  footerBrand: string;
  footerBackHome: string;
  footerLineage: string;
}
