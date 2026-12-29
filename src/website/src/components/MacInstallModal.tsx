import { useEffect, useState } from "react";
import { ArrowRight, ArrowUpRight, Check, Copy, Download, X } from "lucide-react";
import { RELEASE_URLS, type Lang } from "../data/siteData";
import { MacGatekeeperSim } from "./MacGatekeeperSim";
import { sfx } from "../utils/sfx";
import "./MacInstallModal.css";

interface MacInstallModalProps {
  open: boolean;
  lang: Lang;
  version: string;
  macDirectUrl: string;
  macIntelUrl: string;
  onClose: () => void;
}

type PermId = "accessibility" | "screen" | "automation";

const QUARANTINE_CMD = "xattr -dr com.apple.quarantine /Applications/Fuyu.app";

export function MacInstallModal({
  open,
  lang,
  version,
  macDirectUrl,
  macIntelUrl,
  onClose,
}: MacInstallModalProps) {
  const zh = lang === "zh";
  const [step, setStep] = useState(0);
  const [simStage, setSimStage] = useState<0 | 1 | 2 | 3>(0);
  const [wrongClick, setWrongClick] = useState(false);
  const [perms, setPerms] = useState<Record<PermId, boolean>>({
    accessibility: true,
    screen: true,
    automation: false,
  });
  const [activePerm, setActivePerm] = useState<PermId>("accessibility");
  const [copiedCmd, setCopiedCmd] = useState(false);

  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open, onClose]);

  if (!open) return null;

  const stepTabs = zh
    ? ["01 确认与下载", "02 拖进应用程序", "03 模拟系统放行", "04 按需开权限"]
    : ["01 Check & Get", "02 Drag to Apps", "03 Practice Allow", "04 Permissions"];

  const permList: Array<{ id: PermId; titleZh: string; titleEn: string; descZh: string; descEn: string }> = [
    {
      id: "accessibility",
      titleZh: "辅助功能",
      titleEn: "Accessibility",
      descZh: "用于从剪贴板历史一键贴回原窗口、划词翻译，以及读取 QQ / 微信未读数。",
      descEn: "Paste back from clipboard history, quick translate selection, and read IM unread counts.",
    },
    {
      id: "screen",
      titleZh: "屏幕录制",
      titleEn: "Screen Recording",
      descZh: "用于区域截图、窗口透明阴影截图、屏幕贴图与长截图；打开后需重开一次浮屿生效。",
      descEn: "Powers region capture, transparent window shots, screen pins & scrolling capture (relaunch once).",
    },
    {
      id: "automation",
      titleZh: "自动化",
      titleEn: "Automation",
      descZh: "点击岛上的 AI Agent 会话时直接跳回对应终端标签页；首次用到时系统会自动询问。",
      descEn: "Jump straight to the matching terminal tab from an AI session card; prompted on first use.",
    },
  ];

  const handleCopyCmd = () => {
    sfx.approve();
    setCopiedCmd(true);
    if (navigator.clipboard) {
      void navigator.clipboard.writeText(QUARANTINE_CMD).catch(() => {});
    }
    window.setTimeout(() => setCopiedCmd(false), 1600);
  };

  const activePermItem = permList.find((p) => p.id === activePerm);

  return (
    <div className="mac-guide-backdrop" role="dialog" aria-modal="true" onClick={onClose}>
      <div className="mac-guide-modal" onClick={(e) => e.stopPropagation()}>
        <div className="mg-head">
          <div>
            <span className="mg-eyebrow mono">
              {zh ? `MACOS 15+ · APPLE SILICON · 第 ${step + 1} / 4 步` : `MACOS 15+ · APPLE SILICON · STEP ${step + 1} / 4`}
            </span>
            <h3>{zh ? "三分钟，装到 Mac 上" : "Install Fuyu on macOS in 3 minutes"}</h3>
            <p>
              {zh
                ? "Mac 版暂未购买苹果开发者公证，首次打开会被系统拦一次。手动放行仅需这一次，后续打开与更新都不再拦截。"
                : "Fuyu for macOS is unsigned open-source software, so Gatekeeper blocks the first launch once. Future launches and updates open normally."}
            </p>
          </div>
          <button type="button" className="cinema-close" onClick={onClose} aria-label="Close">
            <X size={16} />
          </button>
        </div>

        <div className="mg-tabs" role="tablist">
          {stepTabs.map((label, idx) => (
            <button
              key={label}
              type="button"
              role="tab"
              aria-selected={step === idx}
              className={step === idx ? "active" : ""}
              onClick={() => {
                sfx.click();
                setStep(idx);
              }}
            >
              {label}
            </button>
          ))}
        </div>

        <div className="mg-body">
          {step === 0 && (
            <div className="mg-split">
              <div className="mg-instructions">
                <h4>{zh ? "先确认芯片和系统版本，再下载" : "Check chip & macOS version first"}</h4>
                <ol>
                  <li>
                    {zh
                      ? "点屏幕左上角苹果图标 →「关于本机」，看清芯片是 Apple 还是 Intel，macOS 为 15 或更高。"
                      : "Click  → About This Mac, note whether the chip is Apple or Intel, and confirm macOS 15+."}
                  </li>
                  <li>
                    {zh
                      ? "Apple 芯片下载文件名以 _aarch64.dmg 结尾的安装包，文件会保存在「下载」文件夹里。"
                      : "On Apple silicon, download the _aarch64.dmg installer to your Downloads folder."}
                  </li>
                </ol>
                <div className="mg-dl-row">
                  <a href={macDirectUrl} className="btn btn-solid btn-sm" onClick={() => sfx.approve()}>
                    <Download size={14} />
                    <span>{zh ? `下载 Mac 版 v${version}` : `Download macOS v${version}`}</span>
                  </a>
                  <a href={RELEASE_URLS.macos} target="_blank" rel="noreferrer" className="btn btn-outline btn-sm">
                    <span>GitHub Releases</span>
                    <ArrowUpRight size={13} />
                  </a>
                  {macIntelUrl && (
                    <a href={macIntelUrl} className="btn btn-outline btn-sm" onClick={() => sfx.approve()}>
                      <span>{zh ? "Intel 实验版" : "Intel (experimental)"}</span>
                    </a>
                  )}
                </div>
              </div>

              <div className="mg-screen">
                <div className="mg-menubar mono">
                  <span> {zh ? "访达" : "Finder"}</span>
                  <span>9:41</span>
                </div>
                <div className="mg-about-card">
                  <strong>{zh ? "关于本机" : "About This Mac"}</strong>
                  <div className="mg-about-row">
                    <span>{zh ? "芯片" : "Chip"}</span>
                    <em className="mono">Apple M4 ✓</em>
                  </div>
                  <div className="mg-about-row">
                    <span>macOS</span>
                    <em className="mono">Sequoia 15 ✓</em>
                  </div>
                  <div className="mg-dmg-pill mono">Fuyu_{version}_aarch64.dmg</div>
                </div>
              </div>
            </div>
          )}

          {step === 1 && (
            <div className="mg-split">
              <div className="mg-instructions">
                <h4>{zh ? "把 Fuyu 拖进「应用程序」" : "Drag Fuyu into Applications"}</h4>
                <ol>
                  <li>{zh ? "双击刚下载的 .dmg 文件，等待弹出安装小窗。" : "Double-click the downloaded .dmg file."}</li>
                  <li>
                    {zh
                      ? "按住 Fuyu 图标，拖到右侧「应用程序」文件夹上松手，复制完成后关闭小窗即可。"
                      : "Drag the Fuyu icon onto Applications, wait for copy to finish, then eject the DMG."}
                  </li>
                </ol>
              </div>

              <div className="mg-screen">
                <div className="mg-menubar mono">
                  <span> {zh ? "访达" : "Finder"}</span>
                  <span>9:42</span>
                </div>
                <div className="mg-dmg-window">
                  <div className="mg-app-tile">
                    <span className="mg-app-glyph">屿</span>
                    <strong>Fuyu.app</strong>
                  </div>
                  <ArrowRight size={20} className="mg-drag-arrow" />
                  <div className="mg-app-tile is-folder">
                    <span className="mg-app-glyph">A</span>
                    <strong>{zh ? "应用程序" : "Applications"}</strong>
                  </div>
                </div>
              </div>
            </div>
          )}

          {step === 2 && (
            <div className="mg-split">
              <div className="mg-instructions">
                <h4>{zh ? "首次打开放行（右侧可直接点着练一遍）" : "Allow first launch (try it on the right)"}</h4>
                <ol>
                  <li>{zh ? "在「应用程序」双击 Fuyu，弹出无法验证提示时点「完成」，千万不要点「移到废纸篓」。" : "Open Fuyu in Applications. When blocked, click Done (not Move to Trash)."}</li>
                  <li>{zh ? "打开「系统设置 → 隐私与安全性」，拉到最底部，点 Fuyu 旁的「仍要打开」。" : "Open System Settings → Privacy & Security, scroll to the bottom, and click Open Anyway."}</li>
                  <li>{zh ? "用触控 ID 或开机密码确认，之后双击 Fuyu 即可正常打开。" : "Confirm with Touch ID or password, then launch Fuyu normally."}</li>
                </ol>
                <div className="mg-callout">
                  <strong>{zh ? "找不到「仍要打开」？" : "Can't find Open Anyway?"}</strong>
                  <span>
                    {zh
                      ? "该按钮只在刚试着打开过 Fuyu 后保留约 1 小时。重新双击一次 Fuyu、点「完成」，再立刻回到系统设置查看。"
                      : "macOS only shows it for ~1 hour after a blocked launch attempt. Double-click Fuyu again, click Done, then reopen System Settings."}
                  </span>
                </div>
              </div>

              <div className="mg-screen">
                <div className="mg-menubar mono">
                  <span> {simStage === 3 ? "Fuyu" : zh ? "系统设置" : "System Settings"}</span>
                  <span>9:43</span>
                </div>
                <MacGatekeeperSim
                  lang={lang}
                  stage={simStage}
                  wrongClick={wrongClick}
                  onStageChange={setSimStage}
                  onWrongClick={setWrongClick}
                />
              </div>
            </div>
          )}

          {step === 3 && (
            <div className="mg-split">
              <div className="mg-instructions">
                <h4>{zh ? "按需开启三项系统权限" : "Enable optional permissions as needed"}</h4>
                <p className="mg-perm-lead">
                  {zh
                    ? "首次启动会有新手引导，按你勾选的功能列出对应权限。可以先跳过，日后随时在浮屿「设置 → 通用 → 系统权限」补开。"
                    : "Fuyu's first-run guide only asks for permissions used by features you turn on. You can grant them anytime in Settings → General → Permissions."}
                </p>
                <div className="mg-callout">
                  <strong>{zh ? activePermItem?.titleZh : activePermItem?.titleEn}</strong>
                  <span>{zh ? activePermItem?.descZh : activePermItem?.descEn}</span>
                </div>
              </div>

              <div className="mg-screen">
                <div className="mg-menubar mono">
                  <span> {zh ? "系统权限预览" : "Permissions Preview"}</span>
                  <span>9:44</span>
                </div>
                <div className="mg-perm-list">
                  {permList.map((p) => (
                    <button
                      key={p.id}
                      type="button"
                      className={`mg-perm-row ${activePerm === p.id ? "active" : ""}`}
                      onClick={() => {
                        sfx.click();
                        setActivePerm(p.id);
                        setPerms((prev) => ({ ...prev, [p.id]: !prev[p.id] }));
                      }}
                    >
                      <span>{zh ? p.titleZh : p.titleEn}</span>
                      <span className={`mg-switch ${perms[p.id] ? "on" : ""}`}>
                        <i />
                      </span>
                    </button>
                  ))}
                </div>
              </div>
            </div>
          )}
        </div>

        <div className="mg-foot">
          <div className="mg-cli-shortcut">
            <span className="mg-cli-label">
              {zh ? "熟悉终端？拖进应用程序后可用一行命令代替第 3 步：" : "Prefer Terminal? Replace step 3 with:"}
            </span>
            <div className="mg-cli-code mono">
              <code>{QUARANTINE_CMD}</code>
              <button type="button" onClick={handleCopyCmd}>
                {copiedCmd ? <Check size={13} /> : <Copy size={13} />}
                <span>{copiedCmd ? (zh ? "已复制" : "Copied") : (zh ? "复制" : "Copy")}</span>
              </button>
            </div>
          </div>

          <div className="mg-nav-row">
            <a href={RELEASE_URLS.macGuideDoc} target="_blank" rel="noreferrer" className="mg-doc-link">
              <span>{zh ? "完整图文教程与疑难解答" : "Full macOS Troubleshooting"}</span>
              <ArrowUpRight size={13} />
            </a>

            <div className="mg-step-btns">
              <button
                type="button"
                className="btn btn-subtle btn-sm"
                disabled={step === 0}
                onClick={() => {
                  sfx.click();
                  setStep((s) => Math.max(0, s - 1));
                }}
              >
                {zh ? "上一步" : "Back"}
              </button>
              {step < 3 ? (
                <button
                  type="button"
                  className="btn btn-solid btn-sm"
                  onClick={() => {
                    sfx.click();
                    setStep((s) => Math.min(3, s + 1));
                  }}
                >
                  {zh ? "下一步" : "Next"}
                </button>
              ) : (
                <button type="button" className="btn btn-solid btn-sm" onClick={onClose}>
                  {zh ? "知道了" : "Done"}
                </button>
              )}
            </div>
          </div>
        </div>
      </div>
    </div>
  );
}
