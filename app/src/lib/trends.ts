// Per-game metrics for the Trends tab, and how to smooth them.
import type { GameRow } from "./api";
import { gameTime } from "./format";

export interface TrendMetric {
  label: string;
  value: (game: GameRow) => number | null;
  format: (value: number) => string;
  /** Which direction is good, shown as a hint. */
  isHigherBetter: boolean;
}

const checkpoint = (game: GameRow, minute: number) =>
  game.checkpoints.find((point) => point.minute === minute) ?? null;

const whole = (value: number) => String(Math.round(value));

export const TREND_METRICS: TrendMetric[] = [
  { label: "Supply blocked (s)", value: (game) => game.supplyBlockedSeconds, format: whole, isHigherBetter: false },
  { label: "Chrono used (%)", value: (game) => game.chronoUsedPercent, format: whole, isHigherBetter: true },
  { label: "Nexus idle (%)", value: (game) => game.probeIdlePercent, format: whole, isHigherBetter: false },
  { label: "Spending quotient", value: (game) => game.spendingQuotient, format: whole, isHigherBetter: true },
  { label: "Average unspent", value: (game) => game.averageUnspent, format: whole, isHigherBetter: false },
  {
    label: "Workers at 6:00",
    value: (game) => checkpoint(game, 6)?.workers ?? null,
    format: whole,
    isHigherBetter: true,
  },
  {
    label: "Income at 8:00 (per min)",
    value: (game) => checkpoint(game, 8)?.income ?? null,
    format: whole,
    isHigherBetter: true,
  },
  { label: "2nd base", value: (game) => game.secondBaseSeconds, format: gameTime, isHigherBetter: false },
  { label: "3rd base", value: (game) => game.thirdBaseSeconds, format: gameTime, isHigherBetter: false },
];

/** Mean of the last `window` known values at each point; null until there is one. */
export function rollingAverage(values: (number | null)[], window: number): (number | null)[] {
  const recent: number[] = [];
  return values.map((value) => {
    if (value !== null) {
      recent.push(value);
      if (recent.length > window) recent.shift();
    }
    return recent.length === 0 ? null : recent.reduce((sum, item) => sum + item, 0) / recent.length;
  });
}

export function average(values: (number | null)[]): number | null {
  const known = values.filter((value): value is number => value !== null);
  return known.length === 0 ? null : known.reduce((sum, value) => sum + value, 0) / known.length;
}
