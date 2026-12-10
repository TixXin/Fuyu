import { useEffect, useMemo, useState } from "react";
import { PixelRatio, View } from "react-native";
import Svg, { Path } from "react-native-svg";
import { composePixelJellyfish } from "../../../../../packages/jellyfish-pixel/src/pixelCompose.ts";
import { fitPixelGrid } from "../../../../../packages/jellyfish-pixel/src/pixelFit.ts";
import { PIXEL_GRIDS } from "../../../../../packages/jellyfish-pixel/src/pixelGrids.ts";
import { PIXEL_TICK_MS, poseAt, stillPose, ticksUntilChange } from "../../../../../packages/jellyfish-pixel/src/pixelPoses.ts";
import { PIXEL_STYLES, type PixelJellyfishStyle } from "../../../../../packages/jellyfish-pixel/src/pixelStyles.ts";
import { pixelTones } from "../../../../../packages/jellyfish-pixel/src/pixelTones.ts";
import { useReducedMotion } from "../useReducedMotion.ts";
import { hexRgb, pixelPaths } from "./jellyLook.ts";
import { JELLY_ASPECT, jellyFill, type JellyMood } from "./jellyShape.ts";

const EFFECT_ROOM = 0.25;

type Props = { look: PixelJellyfishStyle; mood: JellyMood; height: number; light: boolean; still?: boolean };

function useTick(mood: JellyMood, moving: boolean): number {
  const [tick, setTick] = useState(0);
  useEffect(() => {
    setTick(0);
    if (!moving) return undefined;
    let now = 0;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const schedule = () => {
      const ahead = ticksUntilChange(mood, now);
      if (!Number.isFinite(ahead)) return;
      timer = setTimeout(() => {
        now += ahead;
        setTick(now);
        schedule();
      }, ahead * PIXEL_TICK_MS);
    };
    schedule();
    return () => clearTimeout(timer);
  }, [mood, moving]);
  return tick;
}

export function PixelJellyfish({ look, mood, height, light, still = false }: Props) {
  const reduced = useReducedMotion();
  const moving = !still && !reduced;
  const tick = useTick(mood, moving);
  const ratio = PixelRatio.get();
  const width = height * JELLY_ASPECT;
  const spec = PIXEL_STYLES[look];
  const fit = fitPixelGrid(height, ratio, spec.grids.map((key) => PIXEL_GRIDS[key].height));
  const grid = PIXEL_GRIDS[spec.grids[fit.index]];
  const pose = moving ? poseAt(mood, tick) : stillPose(mood);
  const fill = jellyFill(mood, light);
  const pale = light && (mood === "idle" || mood === "sleep");
  const poseKey = JSON.stringify(pose);
  const drawn = useMemo(() => {
    const buffer = composePixelJellyfish(grid, spec.paint, JSON.parse(poseKey), pixelTones(spec.paint, hexRgb(fill), light, pale));
    return { buffer, paths: pixelPaths(buffer) };
  }, [grid, spec.paint, poseKey, fill, light, pale]);
  const cell = fit.cell / ratio;
  const snap = (value: number) => Math.round(value * ratio) / ratio;
  const { buffer, paths } = drawn;
  return (
    <View style={{ width, height, marginRight: height * EFFECT_ROOM }} accessible={false}>
      <Svg
        width={buffer.width * cell}
        height={buffer.height * cell}
        viewBox={`0 0 ${buffer.width} ${buffer.height}`}
        style={{ position: "absolute", left: snap((width - grid.width * cell) / 2) - buffer.originX * cell, top: snap((height - grid.height * cell) / 2) - buffer.originY * cell }}
      >
        {paths.map((path) => (
          <Path key={path.fill + path.opacity} d={path.d} fill={path.fill} fillOpacity={path.opacity} />
        ))}
      </Svg>
    </View>
  );
}
