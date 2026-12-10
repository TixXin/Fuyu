import { act } from "react";
import type { Root } from "react-dom/client";
import { I18nProvider } from "../../../src/desktop/ui/i18n";
import { MeetingBannerActions, MeetingBannerNotice } from "../../../src/desktop/ui/features/calendar/MeetingBannerNotice";
import { until } from "../shared/pollUntil";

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

export async function runWeekViewChecks({
  calls,
  check,
}: {
  calls: ReadonlyArray<{ command: string; payload: Record<string, unknown> }>;
  check: (condition: unknown, label: string) => void;
}) {
  const buttons = () => [...document.querySelectorAll<HTMLButtonElement>("#panel .calendar-panel__range")];
  const weekBtn = buttons().find((button) => button.textContent === "周视图")!;
  check(buttons().map((button) => button.textContent).join("|") === "近两日|7 天|周视图", "日历页头支持近两日、7 天与周视图三段切换");

  await act(async () => { weekBtn.click(); });
  const cols = () => [...document.querySelectorAll<HTMLElement>("#panel .calendar-week__col")];
  const todayCol = () => document.querySelector<HTMLElement>("#panel .calendar-week__col--today");
  check(
    cols().length === 7
      && Boolean(todayCol())
      && !document.querySelector("#panel .calendar-month")
      && document.getElementById("panel")!.scrollWidth <= 640,
    "周视图展示整周 7 列、高亮今天、隐藏右侧月历且不撑宽面板",
  );
  const weekJoin = document.querySelector<HTMLButtonElement>("#panel .calendar-week__join")!;
  check(
    Boolean(document.querySelector("#panel .calendar-week__item--allday"))
      && Boolean(document.querySelector("#panel .calendar-week__item--now"))
      && weekJoin.getAttribute("aria-label")?.startsWith("加入「"),
    "周视图区分全天与进行中日程，并在未结束会议卡上提供加入按钮",
  );
  const beforeOpens = calls.filter((call) => call.command === "plugin:opener|open_url").length;
  await act(async () => { weekJoin.click(); });
  await until(() => calls.filter((call) => call.command === "plugin:opener|open_url").length > beforeOpens);
  check(calls.filter((call) => call.command === "plugin:opener|open_url").length > beforeOpens, "周视图里点加入按钮打开会议链接");

  const titleBefore = document.querySelector("#panel .calendar-week__title")?.textContent;
  await act(async () => { document.querySelectorAll<HTMLButtonElement>("#panel .calendar-week__turn")[1].click(); });
  check(
    document.querySelector("#panel .calendar-week__title")?.textContent !== titleBefore
      && Boolean(document.querySelector("#panel .calendar-week__today")),
    "周视图可以翻到下一周并显示回到今天按钮",
  );
  await act(async () => { document.querySelector<HTMLButtonElement>("#panel .calendar-week__today")!.click(); });
  check(
    document.querySelector("#panel .calendar-week__title")?.textContent === titleBefore
      && !document.querySelector("#panel .calendar-week__today"),
    "周视图点今天回到本周",
  );

  const twoDaysBtn = buttons().find((button) => button.textContent === "近两日")!;
  await act(async () => { twoDaysBtn.click(); });
  check(Boolean(document.querySelector("#panel .calendar-month")) && document.querySelectorAll("#panel .calendar-day").length === 2, "从周视图切回近两日恢复议程与月历");
}
