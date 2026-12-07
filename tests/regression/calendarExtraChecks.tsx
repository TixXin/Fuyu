import { act } from "react";
import type { Root } from "react-dom/client";
import { I18nProvider } from "../../src/i18n";
import { MeetingBannerActions, MeetingBannerNotice } from "../../src/features/calendar/MeetingBannerNotice";
import { until } from "./pollUntil";

export async function runMeetingBannerChecks({
  line,
  calls,
  check,
}: {
  line: Root;
  calls: ReadonlyArray<{ command: string; payload: Record<string, unknown> }>;
  check: (condition: unknown, label: string) => void;
}) {
  let bannerDismissed = 0;
  const joinBanner = {
    id: "calendar-meeting:sync:1",
    source: "calendar" as const,
    icon: "bell" as const,
    title: "产品周会",
    detail: "1 分钟后",
    meetingLink: "https://teams.microsoft.com/l/meetup-join/123",
  };
  await act(async () => {
    line.render(
      <I18nProvider>
        <MeetingBannerNotice banner={joinBanner} />
        <MeetingBannerActions banner={joinBanner} pauseMediaOnJoin={false} onDismiss={() => (bannerDismissed += 1)} />
      </I18nProvider>,
    );
  });
  const bannerJoin = document.querySelector<HTMLButtonElement>("#line .island-meeting-join")!;
  check(
    document.querySelector("#line .calendar-banner-notice")?.textContent === "产品周会 · 1 分钟后"
      && bannerJoin.textContent === "立即加入"
      && bannerJoin.getAttribute("aria-label") === "加入「产品周会」的会议",
    "会前强提醒横幅带「立即加入」按钮和读屏标签",
  );
  await act(async () => { bannerJoin.click(); });
  await until(() => calls.some((call) => call.command === "plugin:opener|open_url" && JSON.stringify(call.payload).includes("teams.microsoft.com/l/meetup-join/123")));
  check(bannerDismissed === 1, "点横幅「立即加入」打开会议链接并收起横幅");

  const plainBanner = { ...joinBanner, id: "calendar-meeting:plain:2", title: "会议", meetingLink: null };
  await act(async () => {
    line.render(
      <I18nProvider>
        <MeetingBannerNotice banner={plainBanner} />
        <MeetingBannerActions banner={plainBanner} pauseMediaOnJoin={false} onDismiss={() => (bannerDismissed += 1)} />
      </I18nProvider>,
    );
  });
  check(
    !document.querySelector("#line .island-meeting-join")
      && document.querySelector("#line .calendar-banner-notice")?.textContent === "会议 · 1 分钟后",
    "无会议链接的横幅不显示加入按钮，隐藏标题时写「会议」",
  );
  await act(async () => { document.querySelector<HTMLButtonElement>("#line .screenshot-notice__action")!.click(); });
  check(bannerDismissed === 2, "点关闭按钮收起会前强提醒横幅");
}
