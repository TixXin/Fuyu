import type { Locale } from "./locale.ts";
import type { LinkKind, RelayView } from "./model.ts";

export interface Copy {
  bridgeTitle: string;
  bridgeHint: string;
  enabled: string;
  statusOff: string;
  statusOn: (port: number | null) => string;
  errors: Record<string, string>;
  linkTitle: string;
  direct: string;
  directHint: string;
  port: string;
  relayMode: string;
  relayOff: string;
  relayCustom: string;
  relayHosted: string;
  relayHostedHint: string;
  relayUrl: string;
  relayUrlHint: string;
  accessCode: string;
  accessCodeSet: string;
  accessCodeSave: string;
  accessCodeClear: string;
  relayState: Record<string, string>;
  relayClock: string;
  addresses: string;
  noAddresses: string;
  pairTitle: string;
  pairHint: string;
  pairStart: string;
  pairCancel: string;
  pairCopy: string;
  pairCopied: string;
  pairExpires: (seconds: number) => string;
  pairNeedsOn: string;
  fingerprint: string;
  devicesTitle: string;
  devicesEmpty: string;
  revoke: string;
  links: Record<LinkKind | "offline", string>;
  lastSeen: (when: string) => string;
  deviceRenamed: (former: string, previous?: string) => string;
  safetyTitle: string;
  allowControl: string;
  allowControlHint: string;
  keepAwake: string;
  keepAwakeHint: string;
  keepAwakeBlocked: string;
  desktopName: string;
  desktopNamePlaceholder: string;
  discoverable: string;
  discoverableHint: string;
  discoverableRisk: string;
  requestTitle: (name: string) => string;
  requestBody: (code: string) => string;
  requestAllow: string;
  requestDeny: string;
  outdatedTitle: (name: string) => string;
  outdatedBody: string;
  pushTitle: string;
  pushGateway: string;
  pushOff: string;
  pushMode: string;
  pushModeOff: string;
  pushModeHosted: string;
  pushModeCustom: string;
  pushHostedHint: string;
  pushOn: (count: number) => string;
}

const ZH: Copy = {
  bridgeTitle: "手机远控",
  bridgeHint: "用手机查看和回复电脑上的 AI 会话、处理审批、同步待办。全程端到端加密，中继服务器看不到内容。",
  enabled: "开启手机远控",
  statusOff: "未开启：不占端口，不在后台联网。",
  statusOn: (port) => (port ? `运行中，直连端口 ${port}` : "运行中（只走中继）"),
  errors: {
    PORT_IN_USE: "端口被别的程序占用了，换一个端口再试。",
    LISTEN_FAILED: "直连端口打不开，看看防火墙设置。",
    NO_ADDRESS: "直连和中继都关着，手机连不上，先打开一个。",
    NOT_RUNNING: "先打开手机远控。",
    START_FAILED: "启动失败，稍后再试。",
    BOOK_UNREADABLE: "暂时读不到已配对手机的记录，手机先连不上。读到后会自动恢复，不用重新配对。",
    BOOK_DAMAGED: "已配对手机的记录损坏了，原文件已保留，没有被覆盖。重启浮屿后可以重新配对手机。",
  },
  linkTitle: "连接方式",
  direct: "局域网和 Tailscale 直连",
  directHint: "手机和电脑在同一个网络或同一个 Tailscale 网络里时最快。",
  port: "直连端口",
  relayMode: "中继",
  relayOff: "不用",
  relayCustom: "自建中继",
  relayHosted: "官方托管",
  relayHostedHint: "经过浮屿官方服务器转发。内容用你和手机之间的密钥加密，服务器只看得到加密后的数据，看不到内容。随时可以改成自建中继或不用。",
  relayUrl: "中继地址",
  relayUrlHint: "填自建盲中继的 WebSocket 地址，例如 wss://relay.example.com/ws（部署包见 packages/mobile-relay）。",
  accessCode: "接入码",
  accessCodeSet: "已设置",
  accessCodeSave: "保存",
  accessCodeClear: "清除",
  relayState: { connecting: "正在连接中继…", online: "中继已连上", offline: "中继断开，正在重连", error: "中继拒绝连接", stopped: "中继已停止" },
  relayClock: "电脑时间不准：和中继服务器差了 5 分钟以上，所以连不上。请在系统设置里打开自动校准时间。",
  addresses: "手机会按顺序尝试",
  noAddresses: "暂时没找到局域网地址",
  pairTitle: "配对手机",
  pairHint: "用浮屿手机 App 扫码。二维码 5 分钟内有效，只能用一次。",
  pairStart: "生成配对二维码",
  pairCancel: "作废",
  pairCopy: "复制配对码",
  pairCopied: "已复制",
  pairExpires: (seconds) => `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")} 后失效`,
  pairNeedsOn: "打开手机远控后才能配对。",
  fingerprint: "本机指纹",
  devicesTitle: "已配对的设备",
  devicesEmpty: "还没有配对的手机。",
  revoke: "吊销",
  links: { lan: "局域网", tailscale: "Tailscale", relay: "中继", offline: "离线" },
  lastSeen: (when) => `最近活跃 ${when}`,
  deviceRenamed: (former, previous) => (previous && previous !== former ? `配对时叫「${former}」，曾改名「${previous}」` : `配对时叫「${former}」`),
  safetyTitle: "权限",
  allowControl: "允许远程控制桌面",
  allowControlHint: "默认开。开着时手机才能在需要时把窗口切到前台代为输入；关掉后只能静默发送到终端。",
  keepAwake: "手机连着时一直不让电脑休眠",
  keepAwakeHint: "默认开。即使没有 AI 代理在跑，只要有手机连着也不休眠；有代理在跑时的自动防休眠请在「设置 › AI Agent › 防休眠」里调整。",
  keepAwakeBlocked: "这一项还没生效：电脑还没允许本插件控制电源。请在「设置 › 插件」里打开本插件的详情，点「允许」。",
  desktopName: "在手机上显示的名字",
  desktopNamePlaceholder: "默认用电脑名",
  discoverable: "让同一 Wi‑Fi 下的手机找到这台电脑",
  discoverableHint: "默认关，扫码或粘贴配对码不受影响。打开后手机打开浮屿就能看到这台电脑，点连接后这里会弹出确认。",
  discoverableRisk: "只在家里这类可信的网络里临时打开，配好就关；扫码配对更安全。",
  requestTitle: (name) => `「${name}」想连接这台电脑`,
  requestBody: (code) => `核对码 ${code}。手机上显示的码一样、手机上也点了「核对码一致」，再点「码一致，允许」。`,
  requestAllow: "码一致，允许",
  requestDeny: "拒绝",
  outdatedTitle: (name) => `「${name}」用旧版手机 App 请求配对，已拒绝`,
  outdatedBody: "请先升级手机上的浮屿，或者改用扫码配对。",
  pushTitle: "锁屏提醒",
  pushGateway: "推送网关",
  pushOff: "没填推送网关，所以不发锁屏提醒：App 被系统关掉后，电脑上来了审批手机也不会响。填自托管中继的 https 地址（中继要打开推送），或选「官方托管」。",
  pushMode: "推送网关",
  pushModeOff: "不用",
  pushModeHosted: "官方托管",
  pushModeCustom: "自建",
  pushHostedHint: "经过浮屿官方推送服务器：它只知道要给哪台手机发一条固定文案的提醒，看不到任何会话或审批内容。",
  pushOn: (count) => `已登记推送的手机：${count} 台。审批到达、会话做完或出错时提醒（手机上可以分别关）；手机开着 App 时不发。内容端到端加密，网关只看得到固定文案。`,
};

const EN: Copy = {
  bridgeTitle: "Phone remote",
  bridgeHint: "Read and answer the AI sessions on this computer, handle approvals and sync todos from your phone. End-to-end encrypted: a relay never sees the content.",
  enabled: "Turn on phone remote",
  statusOff: "Off: no port open, nothing running in the background.",
  statusOn: (port) => (port ? `Running, direct port ${port}` : "Running (relay only)"),
  errors: {
    PORT_IN_USE: "Another program is using that port. Pick another one.",
    LISTEN_FAILED: "The direct port could not be opened. Check the firewall.",
    NO_ADDRESS: "Direct links and the relay are both off, so a phone cannot connect. Turn one on.",
    NOT_RUNNING: "Turn on phone remote first.",
    START_FAILED: "Could not start. Try again later.",
    BOOK_UNREADABLE: "The list of paired phones cannot be read right now, so phones cannot connect. It recovers by itself once the list can be read; there is no need to pair again.",
    BOOK_DAMAGED: "The list of paired phones is damaged. The original file was kept and not overwritten. Restart Fuyu to pair your phones again.",
  },
  linkTitle: "Connection",
  direct: "Direct over LAN and Tailscale",
  directHint: "Fastest when the phone is on the same network or the same Tailscale network.",
  port: "Direct port",
  relayMode: "Relay",
  relayOff: "None",
  relayCustom: "My own relay",
  relayHosted: "Fuyu hosted",
  relayHostedHint: "Goes through Fuyu's servers. The content is encrypted with keys only your computer and phone hold, so the servers see scrambled data and cannot read it. Switch to your own relay or turn it off any time.",
  relayUrl: "Relay address",
  relayUrlHint: "The WebSocket address of your blind relay, such as wss://relay.example.com/ws (see packages/mobile-relay to deploy one).",
  accessCode: "Access code",
  accessCodeSet: "Set",
  accessCodeSave: "Save",
  accessCodeClear: "Clear",
  relayState: { connecting: "Connecting to the relay…", online: "Relay connected", offline: "Relay lost, reconnecting", error: "The relay refused the connection", stopped: "Relay stopped" },
  relayClock: "This computer's clock is more than 5 minutes off from the relay, so it was refused. Turn on automatic time in system settings.",
  addresses: "The phone tries, in order",
  noAddresses: "No LAN address found yet",
  pairTitle: "Pair a phone",
  pairHint: "Scan with the Fuyu phone app. The code works once, for 5 minutes.",
  pairStart: "Show pairing code",
  pairCancel: "Discard",
  pairCopy: "Copy pairing code",
  pairCopied: "Copied",
  pairExpires: (seconds) => `Expires in ${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`,
  pairNeedsOn: "Turn on phone remote to pair.",
  fingerprint: "This computer's fingerprint",
  devicesTitle: "Paired devices",
  devicesEmpty: "No phone paired yet.",
  revoke: "Revoke",
  links: { lan: "LAN", tailscale: "Tailscale", relay: "Relay", offline: "Offline" },
  lastSeen: (when) => `Last seen ${when}`,
  deviceRenamed: (former, previous) => (previous && previous !== former ? `Paired as "${former}", was "${previous}"` : `Paired as "${former}"`),
  safetyTitle: "Permissions",
  allowControl: "Allow remote control of the desktop",
  allowControlHint: "On by default. When on, the phone may bring a window to the front to type for you; when off it can only send silently to terminals.",
  keepAwake: "Always keep awake while a phone is connected",
  keepAwakeHint: "On by default. Prevents sleep whenever a phone is connected, even with no AI agent running. Adjust agent-driven keep-awake under Settings › AI Agent › Keep awake.",
  keepAwakeBlocked: "This is not working yet: the computer has not allowed this plugin to control power. Open this plugin's details under Settings › Plugins and tap Allow.",
  desktopName: "Name shown on the phone",
  desktopNamePlaceholder: "The computer's name",
  discoverable: "Let phones on the same Wi-Fi find this computer",
  discoverableHint: "Off by default; scanning or pasting a pairing code still works. When on, phones running Fuyu see this computer and tapping Connect asks you here first.",
  discoverableRisk: "Turn it on only briefly on a network you trust, such as at home, and off again once paired; scanning the pairing code is safer.",
  requestTitle: (name) => `"${name}" wants to connect to this computer`,
  requestBody: (code) => `Check code ${code}. Allow only if the phone shows the same code and you tapped "Codes match" there too.`,
  requestAllow: "Codes match, allow",
  requestDeny: "Deny",
  outdatedTitle: (name) => `"${name}" asked to pair from an old phone app and was turned down`,
  outdatedBody: "Update Fuyu on the phone first, or pair by scanning the code instead.",
  pushTitle: "Lock screen alerts",
  pushGateway: "Push gateway",
  pushOff: "No push gateway, so no lock screen alerts: once the system closes the app, the phone stays silent when an approval comes up. Enter your self-hosted relay's https address (with push turned on there), or choose Fuyu hosted.",
  pushMode: "Push gateway",
  pushModeOff: "Off",
  pushModeHosted: "Fuyu hosted",
  pushModeCustom: "My own",
  pushHostedHint: "Goes through Fuyu's push server. It only learns which phone to send a fixed-text reminder to and never sees any session or approval content.",
  pushOn: (count) => `Phones registered for push: ${count}. They hear about approvals, finished turns and errors (each can be turned off on the phone), but not while the app is open. Contents are end-to-end encrypted; the gateway sees only fixed text.`,
};

export const TEXT: Record<Locale, Copy> = { "zh-CN": ZH, en: EN };

const clockRefused = (relay: RelayView) => relay.error === "ROOM_PROOF_CLOCK" && relay.state !== "online" && relay.state !== "stopped";

export function relayNeedsAttention(relay: RelayView): boolean {
  return relay.state === "error" || clockRefused(relay);
}

export function relayLine(copy: Copy, relay: RelayView): string {
  return clockRefused(relay) ? copy.relayClock : copy.relayState[relay.state];
}
