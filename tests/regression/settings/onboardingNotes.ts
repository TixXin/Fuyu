import { BUNDLED_RELEASES } from "../../../src/desktop/ui/features/updater/bundledReleases";
import { resolveGuideSpan } from "../../../src/desktop/ui/windows/onboarding/whatsNewSpan";

export function releaseNotesLoaded(fromVersion: string, appVersion: string) {
  return Promise.all(resolveGuideSpan(BUNDLED_RELEASES, fromVersion, appVersion).releases.map((release) => release.load()));
}
