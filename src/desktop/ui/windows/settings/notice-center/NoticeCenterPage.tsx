import { useTranslation } from "../../../i18n";
import { SettingsFootnote } from "../../../components/settings/SettingsFootnote";
import { SettingsGroup } from "../../../components/settings/SettingsGroup";
import { SlotView } from "../../../features/plugin-kernel/SlotView";
import { noticeSources, type NoticeSourceProps } from "../../../features/plugin-kernel/settingsSlots";
import { NoticePauseRow } from "./NoticePauseRow";
import { SystemNoticeSource } from "./SystemNoticeSource";
import "../../../components/settings/NoticeSourceRow.css";

noticeSources.add({ id: "noticeCenter.system", category: "noticeCenter", order: 60, component: SystemNoticeSource });

export function NoticeCenterPage(props: NoticeSourceProps) {
  const text = useTranslation().settings.noticeCenter;
  return (
    <>
      <SettingsGroup><NoticePauseRow /></SettingsGroup>
      <SettingsGroup title={text.title} hint={text.hint} footer={<SettingsFootnote text={text.footer} />}>
        <div className="notice-sources">
          <div className="notice-sources__head" aria-hidden="true">
            <span>{text.columns.source}</span>
            <span>{text.columns.island}</span>
            <span>{text.columns.sound}</span>
            <span>{text.columns.phone}</span>
          </div>
          <SlotView slot={noticeSources} group="noticeCenter" props={props} />
        </div>
      </SettingsGroup>
    </>
  );
}
