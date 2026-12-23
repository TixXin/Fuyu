import { useLayoutEffect, useRef, useState } from "react";
import { SettingsGroup } from "../../../components/settings/SettingsGroup";
import { SettingsLinkButton } from "../../../components/settings/SettingsLinkButton";
import { SettingsRow } from "../../../components/settings/SettingsRow";
import { useLocale, useTranslation } from "../../../i18n";
import { CommunityCard } from "./CommunityCard";
import { CommunityQrViewer } from "./CommunityQrViewer";
import { openCommunityLink } from "./communityActions.ts";
import { COMMUNITY_PAGE_URL, groupsFor, isExpired, type CommunityGroup } from "./communityGroups.ts";
import { useCommunityImages } from "./useCommunityImages.ts";
import { useCommunityList } from "./useCommunityList.ts";
import "./CommunitySection.css";

export function CommunitySection() {
  const { settings, localeTag } = useTranslation();
  const text = settings.project.community;
  const { locale } = useLocale();
  const { state, retry } = useCommunityList();
  const savedAt = state.status === "ready" ? state.savedAt : null;
  const images = useCommunityImages(state.status === "ready" ? state.list : null, savedAt !== null);
  const [viewing, setViewing] = useState<string | null>(null);
  const groups = state.status === "ready" ? groupsFor(state.list.groups, locale) : [];
  const zoomable = groups.filter((group) => group.qr && !isExpired(group));
  const viewIndex = zoomable.findIndex((group) => group.id === viewing);

  const lastViewed = useRef<string | null>(null);

  useLayoutEffect(() => {
    if (viewing !== null || lastViewed.current === null) return;
    document.querySelector<HTMLElement>(`[data-community-qr='${lastViewed.current}']`)?.focus();
    lastViewed.current = null;
  }, [viewing]);

  const time = (at: number) => new Date(at).toLocaleString(localeTag, { dateStyle: "medium", timeStyle: "short" });
  const imageNote = (group: CommunityGroup) => {
    const at = savedAt === null ? images.savedAtOf(group) : null;
    return at === null ? null : text.imageSavedAt(time(at));
  };

  const close = () => {
    lastViewed.current = viewing;
    setViewing(null);
  };

  if (state.status !== "ready" || groups.length === 0) {
    return (
      <SettingsGroup title={text.title}>
        {state.status === "loading" && <SettingsRow title={text.loading} searchable={false} />}
        {state.status === "failed" && (
          <SettingsRow
            title={text.failed}
            searchable={false}
            control={
              <>
                <SettingsLinkButton onClick={retry}>{text.retry}</SettingsLinkButton>
                <SettingsLinkButton onClick={() => openCommunityLink(COMMUNITY_PAGE_URL)}>{text.openPage}</SettingsLinkButton>
              </>
            }
          />
        )}
        {state.status === "ready" && <SettingsRow title={text.empty} searchable={false} />}
      </SettingsGroup>
    );
  }

  return (
    <SettingsGroup title={text.title} plain>
      {savedAt !== null && (
        <p className="community-saved" role="status">
          <span>{text.savedAt(time(savedAt))}</span>
          <SettingsLinkButton onClick={retry}>{text.retry}</SettingsLinkButton>
        </p>
      )}
      <div className="community-grid">
        {groups.map((group) => (
          <CommunityCard
            key={group.id}
            group={group}
            src={images.srcOf(group)}
            imageNote={imageNote(group)}
            onImageError={() => images.fail(group)}
            onImageSlow={() => images.slow(group)}
            onRetry={() => (savedAt === null ? images.retry(group) : retry())}
            onZoom={() => setViewing(group.id)}
          />
        ))}
      </div>
      {viewIndex >= 0 && (
        <CommunityQrViewer
          groups={zoomable}
          index={viewIndex}
          srcOf={images.srcOf}
          onImageError={images.fail}
          onIndex={(next) => setViewing(zoomable[next]?.id ?? null)}
          onClose={close}
        />
      )}
    </SettingsGroup>
  );
}
