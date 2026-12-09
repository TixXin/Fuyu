import { RotateCcw, ShieldCheck } from "lucide-react";
import type { Lang } from "../data/siteData";
import { sfx } from "../utils/sfx";

interface MacGatekeeperSimProps {
  lang: Lang;
  stage: 0 | 1 | 2 | 3;
  wrongClick: boolean;
  onStageChange: (next: 0 | 1 | 2 | 3) => void;
  onWrongClick: (wrong: boolean) => void;
}

export function MacGatekeeperSim({
  lang,
  stage,
  wrongClick,
  onStageChange,
  onWrongClick,
}: MacGatekeeperSimProps) {
  const zh = lang === "zh";

  const reset = () => {
    sfx.click();
    onStageChange(0);
    onWrongClick(false);
  };

  if (stage === 0) {
    return (
      <div className="mg-sim-dialog">
        <strong>{zh ? "未打开“Fuyu”" : "“Fuyu” Not Opened"}</strong>
        <p>
          {zh
            ? "Apple 无法验证“Fuyu”是否包含可能危害 Mac 安全或泄漏隐私的恶意软件。"
            : "Apple could not verify “Fuyu” is free of malware."}
        </p>
        <div className="mg-sim-actions">
          <button
            type="button"
            className="mg-sim-btn primary"
            onClick={() => {
              sfx.approve();
              onWrongClick(false);
              onStageChange(1);
            }}
          >
            {zh ? "完成" : "Done"}
          </button>
          <button
            type="button"
            className="mg-sim-btn danger"
            onClick={() => {
              sfx.deny();
              onWrongClick(true);
            }}
          >
            {zh ? "移到废纸篓" : "Move to Trash"}
          </button>
        </div>
        <span className={`mg-sim-tip ${wrongClick ? "is-warn" : ""}`}>
          {wrongClick
            ? zh ? "别点这个！真误点了也没事，回第 2 步重拖一次就行。" : "Not this one! If clicked by mistake, simply re-drag from step 2."
            : zh ? "提示：点击高亮的「完成」继续演练" : "Hint: click Done to continue"}
        </span>
      </div>
    );
  }

  if (stage === 1) {
    return (
      <div className="mg-sim-settings">
        <span className="mg-sim-crumb">{zh ? "隐私与安全性 → 安全性（底部）" : "Privacy & Security → Security"}</span>
        <div className="mg-sim-row">
          <span>{zh ? "已阻止打开“Fuyu”以保护 Mac。" : "“Fuyu” was blocked to protect your Mac."}</span>
          <button
            type="button"
            className="mg-sim-btn primary"
            onClick={() => {
              sfx.approve();
              onStageChange(2);
            }}
          >
            {zh ? "仍要打开" : "Open Anyway"}
          </button>
        </div>
      </div>
    );
  }

  if (stage === 2) {
    return (
      <div className="mg-sim-dialog">
        <strong>{zh ? "“隐私与安全性”想要进行更改" : "Privacy & Security wants to make changes"}</strong>
        <p>{zh ? "使用触控 ID 或输入开机密码以允许打开 Fuyu。" : "Use Touch ID or enter your password to allow."}</p>
        <div className="mg-sim-actions">
          <button
            type="button"
            className="mg-sim-btn primary"
            onClick={() => {
              sfx.approve();
              onStageChange(3);
            }}
          >
            {zh ? "确认放行" : "Authorize"}
          </button>
        </div>
      </div>
    );
  }

  return (
    <div className="mg-sim-done">
      <div className="mg-sim-island-pill">
        <ShieldCheck size={14} />
        <span>{zh ? "浮屿已就绪" : "Fuyu Ready"}</span>
      </div>
      <strong>{zh ? "放行完成！" : "All set!"}</strong>
      <p>{zh ? "以后直接双击图标就能打开，自动更新也不会再拦截。" : "Future launches and updates will open directly."}</p>
      <button type="button" className="btn btn-subtle btn-sm" onClick={reset}>
        <RotateCcw size={12} />
        <span>{zh ? "再练一遍" : "Practice Again"}</span>
      </button>
    </div>
  );
}
