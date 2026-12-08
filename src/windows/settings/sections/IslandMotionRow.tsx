import { useEffect, useRef, useState, type CSSProperties } from "react";
import { Play } from "lucide-react";
import { useTranslation } from "../../../i18n";
import { SettingsChoice } from "../../../components/settings/SettingsChoice";
import { SettingsRow } from "../../../components/settings/SettingsRow";
import { SettingsSliderRow } from "../../../components/settings/SettingsSliderRow";
import { SettingsThumbStrip } from "../../../components/settings/SettingsThumbStrip";
import { DEFAULT_ISLAND_MOTION_SPEED, MAX_ISLAND_MOTION_SPEED, MIN_ISLAND_MOTION_SPEED } from "../../../lib/settings/settings";
import { useReducedMotion } from "../../../lib/theme/useReducedMotion";
import { ISLAND_MOTIONS, islandMotionTiming, islandMotionVariables } from "../../../lib/theme/islandMotion";
import type { IslandBounce, IslandMotion } from "../../../lib/settings/types";
import { MotionThumb } from "./motion/MotionThumb";
import { useThumbPointer } from "./useThumbPointer";
import "./IslandMotionRow.css";

const HOLD_MS = 700;

export function IslandMotionRow({
  value,
  bounce,
  speed,
  showBounce,
  islandColor,
  onChange,
  onBounceChange,
  onSpeedChange,
}: {
  value: IslandMotion;
  bounce: IslandBounce;
  speed: number;
  showBounce: boolean;
  islandColor: string;
  onChange: (value: IslandMotion) => void;
  onBounceChange: (value: IslandBounce) => void;
  onSpeedChange: (value: number) => void;
}) {
  const t = useTranslation().settings;
  const text = t.expand;
  const layout = t.layout;
  const reducedMotion = useReducedMotion();
  const { pointed, handlers } = useThumbPointer();
  const [open, setOpen] = useState(false);
  const timer = useRef<number | undefined>(undefined);
  useEffect(() => () => window.clearTimeout(timer.current), []);

  const play = (motion: IslandMotion, strength: IslandBounce, motionSpeed = speed) => {
    window.clearTimeout(timer.current);
    setOpen(true);
    const timing = islandMotionTiming(motion, "open", reducedMotion, strength, motionSpeed);
    timer.current = window.setTimeout(() => setOpen(false), timing.width + (timing.widthDelay ?? 0) + HOLD_MS);
  };
  const labels: Record<IslandMotion, string> = {
    unified: text.motionUnified,
    pop: text.motionPop,
    lively: text.motionLively,
    spring: text.motionSpring,
    snappy: text.motionSnappy,
    soft: text.motionSoft,
    unfold: text.motionUnfold,
    grow: text.motionGrow,
    smooth: text.motionSmooth,
    fast: text.motionFast,
    bouncy: text.motionBouncy,
    none: text.motionNone,
  };
  const bounces = [
    { value: "subtle", label: text.bounceSubtle },
    { value: "regular", label: text.bounceRegular },
    { value: "bouncy", label: text.bounceBouncy },
  ] as const;

  return (
    <>
      <SettingsRow className="island-motion-row" title={text.motionCurve} description={text.motionHint}>
        <div className="island-motion-preview" data-search="off" style={islandMotionVariables(value, open ? "open" : "close", reducedMotion, bounce, speed) as CSSProperties}>
          <div className={`island-motion-preview__island${open ? " island-motion-preview__island--open" : ""}`}>
            <span className="island-motion-preview__line" />
            <span className="island-motion-preview__line island-motion-preview__line--short" />
          </div>
          <button type="button" className="island-motion-preview__play" aria-label={text.motionPlay} title={text.motionPlay} onClick={() => play(value, bounce, speed)}>
            <Play size={14} />
          </button>
        </div>
        <div className="island-motion-row__strip" {...handlers}>
          <SettingsThumbStrip<IslandMotion>
            options={ISLAND_MOTIONS.map((motion) => ({ value: motion, label: labels[motion], hint: text.motionHints[motion] }))}
            value={value}
            ariaLabel={text.motion}
            onChange={(motion) => {
              onChange(motion);
              play(motion, bounce, speed);
            }}
            renderArt={(motion) => <MotionThumb motion={motion} bounce={bounce} speed={speed} play={!reducedMotion && pointed === motion} islandColor={islandColor} />}
          />
        </div>
      </SettingsRow>
      {showBounce && (
        <SettingsRow
          indent
          title={text.bounce}
          description={text.bounceHint}
          control={
            <SettingsChoice<IslandBounce>
              value={bounce}
              options={bounces}
              ariaLabel={text.bounce}
              onChange={(strength) => {
                onBounceChange(strength);
                if (value === "pop") play(value, strength, speed);
              }}
            />
          }
        />
      )}
      {value !== "none" && (
        <SettingsSliderRow
          title={text.motionSpeed}
          description={text.motionSpeedHint}
          value={speed}
          min={MIN_ISLAND_MOTION_SPEED}
          max={MAX_ISLAND_MOTION_SPEED}
          step={0.05}
          format={(multiplier) => `${Number(multiplier.toFixed(2))}×`}
          defaultValue={DEFAULT_ISLAND_MOTION_SPEED}
          resetLabel={layout.resetToDefault}
          onChange={(nextSpeed) => {
            onSpeedChange(nextSpeed);
            play(value, bounce, nextSpeed);
          }}
        />
      )}
    </>
  );
}
