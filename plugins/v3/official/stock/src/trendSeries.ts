import { tradingMinute, tradingSpan } from "./market.ts";
import { VOLUME_BAR_MINUTES, marketOf, volumeBarIndex, type TrendSeries, type VolumeMove } from "./model.ts";

const MAX_TREND_POINTS = 64;

export interface TrendSample {
  clock: number;
  price: number;
  volume: number;
}

interface PlacedSample {
  minute: number;
  price: number;
  volume: number;
}

export function downsample<T>(points: readonly T[], max: number = MAX_TREND_POINTS): T[] {
  if (points.length <= max) return [...points];
  const out: T[] = [];
  const step = (points.length - 1) / (max - 1);
  for (let i = 0; i < max; i += 1) {
    out.push(points[Math.round(i * step)]);
  }
  return out;
}

function placeSamples(samples: readonly TrendSample[], id: string): PlacedSample[] {
  const market = marketOf(id);
  const placed: PlacedSample[] = [];
  samples.forEach((sample, index) => {
    const minute = tradingMinute(market, sample.clock) ?? index;
    const last = placed[placed.length - 1];
    if (last && minute <= last.minute) {
      last.price = sample.price;
      last.volume += sample.volume;
      return;
    }
    placed.push({ minute, price: sample.price, volume: sample.volume });
  });
  return placed;
}

function volumeBars(placed: readonly PlacedSample[], span: number): { volumes: number[]; moves: VolumeMove[] } {
  const count = Math.max(1, Math.ceil(span / VOLUME_BAR_MINUTES));
  const volumes = new Array<number>(count).fill(0);
  const closes = new Array<number | null>(count).fill(null);
  for (const { minute, price, volume } of placed) {
    const index = volumeBarIndex(minute, count);
    volumes[index] += volume;
    closes[index] = price;
  }
  let before = placed[0].price;
  const moves = closes.map((close): VolumeMove => {
    if (close === null) return 0;
    const move = close > before ? 1 : close < before ? -1 : 0;
    before = close;
    return move;
  });
  return { volumes, moves };
}

export function buildTrendSeries(id: string, preClose: number | null, samples: readonly TrendSample[]): TrendSeries | null {
  const placed = placeSamples(samples, id);
  if (placed.length < 2) return null;
  const span = tradingSpan(marketOf(id)) ?? placed[placed.length - 1].minute;
  const shown = downsample(placed);
  return {
    id,
    preClose,
    points: shown.map((sample) => sample.price),
    minutes: shown.map((sample) => sample.minute),
    span,
    ...volumeBars(placed, span),
    updatedAt: Date.now(),
  };
}
