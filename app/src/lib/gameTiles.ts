// The figures shown as tiles at the top of a game page.
import type { GameDetail, GameRow, TimeRange } from "./api";
import { gameTime } from "./format";
import { METRICS, type TrendMetric } from "./trends";

/** Tiles are shown in these groups, in this order. */
export const TILE_GROUPS = ["Macro", "Economy", "Timings"] as const;
export type TileGroup = (typeof TILE_GROUPS)[number];

export interface TileSpec {
  label: string;
  group: TileGroup;
  value: string;
  detail: string | null;
  info: string | null;
  /** What the tile is compared with pros on, and this game's value of it (null: no comparison). */
  metric: TrendMetric | null;
  metricValue: number | null;
}

const totalSeconds = (ranges: TimeRange[]) =>
  Math.round(ranges.reduce((sum, range) => sum + range.endSeconds - range.startSeconds, 0));

const plural = (count: number, word: string) => `${count} ${word}${count === 1 ? "" : "s"}`;

function tile(label: string, group: TileGroup, value: string, extra: Partial<TileSpec> = {}): TileSpec {
  return { label, group, value, detail: null, info: null, metric: null, metricValue: null, ...extra };
}

/** Tiles for a metric that only own games' rows carry; none without a value. */
function rowTile(label: string, metric: TrendMetric, row: GameRow | null, detail: string | null = null): TileSpec[] {
  const value = row === null ? null : metric.value(row);
  return value === null ? [] : [tile(label, "Economy", metric.format(value), { detail, metric, metricValue: value })];
}

function macroTiles(detail: GameDetail, row: GameRow | null): TileSpec[] {
  const tiles: TileSpec[] = [];
  if (detail.race === "Protoss") {
    const idleSeconds = totalSeconds(detail.probeGaps);
    const percent = row?.probeIdlePercent ?? null;
    tiles.push(
      tile("Nexus idle", "Macro", percent === null ? `${idleSeconds}s` : `${Math.round(percent)}%`, {
        detail: percent === null ? "over all Nexuses" : `${idleSeconds}s over all Nexuses`,
        info: "Nexus time not spent making Probes, summed over Nexuses, while below 70 workers.",
        metric: METRICS.nexusIdle,
        metricValue: percent,
      }),
    );
  }
  if (detail.chrono) {
    const { casts } = detail.chrono;
    const available = Math.floor(detail.chrono.castsAvailable);
    const wasted = `${Math.floor(detail.chrono.castsWasted)} wasted at full energy`;
    const percent = row?.chronoUsedPercent ?? null;
    tiles.push(
      tile("Chrono used", "Macro", percent === null ? `${casts} of ${available}` : `${Math.round(percent)}%`, {
        detail: percent === null ? wasted : `${casts} of ${available}, ${wasted}`,
        info: "Chrono Boosts cast out of those the Nexuses' energy allowed. Wasted: energy left sitting at full.",
        metric: METRICS.chronoUsed,
        metricValue: percent,
      }),
    );
  }
  const inject = detail.inject;
  if (inject && inject.uptimePercent !== null) {
    tiles.push(
      tile("Inject uptime", "Macro", `${Math.round(inject.uptimePercent)}%`, {
        detail: `${plural(inject.injects, "inject")}, to ${inject.windowMinutes}:00`,
        info: `Share of Hatchery time under inject, from the first Queen until ${inject.windowMinutes}:00.`,
        metric: METRICS.injectUptime,
        metricValue: row === null ? null : inject.uptimePercent,
      }),
    );
  }
  return tiles;
}

/** `row` is the game's own row (own games only); without it nothing is compared with pros.
 * Tiles compare the value they show. */
export function gameTiles(detail: GameDetail, row: GameRow | null): TileSpec[] {
  const compared = (value: number | null) => (row === null ? null : value);
  const supplyBlocked = totalSeconds(detail.supplyBlocks);
  const tiles: TileSpec[] = [
    tile("Supply blocked", "Macro", `${supplyBlocked}s`, {
      detail: plural(detail.supplyBlocks.length, "block"),
      info: "Time spent at the supply cap, below 200 supply.",
      metric: METRICS.supplyBlocked,
      metricValue: compared(supplyBlocked),
    }),
    ...macroTiles(detail, row),
    tile("Workers built", "Economy", String(detail.workersBuilt)),
    ...rowTile("Workers at 6:00", METRICS.workersAt6, row),
    ...rowTile("Income at 8:00", METRICS.incomeAt8, row, "per minute"),
  ];
  if (detail.spendingQuotient !== null) {
    tiles.push(
      tile("Spending quotient", "Economy", String(Math.round(detail.spendingQuotient)), {
        info: "How well spending keeps up with income; higher is better. Its scale isn't calibrated, so compare it with pros.",
        metric: METRICS.spendingQuotient,
        metricValue: compared(detail.spendingQuotient),
      }),
    );
  }
  if (detail.averageUnspent !== null) {
    tiles.push(
      tile("Average unspent", "Economy", String(Math.round(detail.averageUnspent)), {
        info: "Minerals and gas in the bank, averaged over the game.",
        metric: METRICS.averageUnspent,
        metricValue: compared(detail.averageUnspent),
      }),
    );
  }
  for (const [label, seconds, metric] of [
    ["2nd base", detail.secondBaseSeconds, METRICS.secondBase],
    ["3rd base", detail.thirdBaseSeconds, METRICS.thirdBase],
  ] as const) {
    if (seconds !== null) tiles.push(tile(label, "Timings", gameTime(seconds), { metric, metricValue: compared(seconds) }));
  }
  return tiles;
}
