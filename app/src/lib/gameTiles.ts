// The figures shown as tiles at the top of a game page.
import type { GameDetail, GameRow, WorkerTarget } from "./api";
import { gameTime } from "./format";
import { spanFigures, spanValues, type MinuteSpan } from "./timeRange";
import { isHit, targetResults } from "./workerTargets";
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

const plural = (count: number, word: string) => `${count} ${word}${count === 1 ? "" : "s"}`;

function tile(label: string, group: TileGroup, value: string, extra: Partial<TileSpec> = {}): TileSpec {
  return { label, group, value, detail: null, info: null, metric: null, metricValue: null, ...extra };
}

/** Tiles for a metric that only own games' rows carry; none without a value. */
function rowTile(label: string, metric: TrendMetric, row: GameRow | null, detail: string | null = null): TileSpec[] {
  const value = row === null ? null : metric.value(row);
  return value === null ? [] : [tile(label, "Economy", metric.format(value), { detail, metric, metricValue: value })];
}

function macroTiles(detail: GameDetail, span: MinuteSpan, compared: Compared): TileSpec[] {
  const figures = spanFigures(detail.minutes, span);
  const values = spanValues(detail.minutes, span, detail.durationSeconds);
  const tiles: TileSpec[] = [];
  if (values.probeIdlePercent !== null) {
    tiles.push(
      tile("Town hall idle", "Macro", `${Math.round(values.probeIdlePercent)}%`, {
        detail: `${Math.round(figures.probeIdleSeconds ?? 0)}s over all town halls`,
        info:
          "Nexus or Command Center time not spent making workers, summed over them, while below 70 workers. " +
          "Morphing into an Orbital or Planetary Fortress and flying don't count.",
        metric: METRICS.nexusIdle,
        metricValue: compared(values.probeIdlePercent),
      }),
    );
  }
  if (figures.chrono && values.chronoUsedPercent !== null) {
    const { casts, available, wasted } = figures.chrono;
    tiles.push(
      tile("Chrono used", "Macro", `${Math.round(values.chronoUsedPercent)}%`, {
        detail: `${casts} of ${Math.floor(available)}, ${Math.floor(wasted)} wasted at full energy`,
        info: "Chrono Boosts cast out of those the Nexuses' energy allowed. Wasted: energy left sitting at full.",
        metric: METRICS.chronoUsed,
        metricValue: compared(values.chronoUsedPercent),
      }),
    );
  }
  if (figures.inject && values.injectUptimePercent !== null) {
    tiles.push(
      tile("Inject uptime", "Macro", `${Math.round(values.injectUptimePercent)}%`, {
        detail: plural(figures.inject.injects, "inject"),
        info: "Share of Hatchery time under inject, from the first Queen, while below 198 supply.",
        metric: METRICS.injectUptime,
        metricValue: compared(values.injectUptimePercent),
      }),
    );
  }
  if (values.larvaIdlePercent !== null) {
    tiles.push(
      tile("Idle larva", "Macro", `${Math.round(values.larvaIdlePercent)}%`, {
        detail: `${Math.round(figures.larvaIdleSeconds ?? 0)}s over all Hatcheries`,
        info: "Share of Hatchery time sitting at 3 or more larvae, when it makes no more on its own; while below 198 supply.",
        metric: METRICS.larvaIdle,
        metricValue: compared(values.larvaIdlePercent),
      }),
    );
  }
  return tiles;
}

const WORKERS_AT_6_MINUTE = 6;

/** One tile per worker target the game lasted to: the count then, against the target. */
function targetTiles(detail: GameDetail, targets: WorkerTarget[]): TileSpec[] {
  return targetResults(detail.minutes, detail.durationSeconds, targets).flatMap((result) => {
    if (result.workers === null) return [];
    const gap = result.workers - result.target.workers;
    return [
      tile(`Workers at ${result.target.minute}:00`, "Economy", String(result.workers), {
        detail: `target ${result.target.workers}${isHit(result) ? ", reached" : `, ${-gap} short`}`,
        info: "Your worker target for this matchup, set in Settings.",
      }),
    ];
  });
}

/** A tile's value as compared with pros: only for the owner's own games (`row` given). */
type Compared = (value: number | null) => number | null;

/** `row` is the game's own row (own games only); without it nothing is compared with pros.
 * Time-based tiles cover `span`; tiles compare the value they show. */
export function gameTiles(
  detail: GameDetail,
  row: GameRow | null,
  span: MinuteSpan,
  targets: WorkerTarget[],
): TileSpec[] {
  const compared: Compared = (value) => (row === null ? null : value);
  const figures = spanFigures(detail.minutes, span);
  const values = spanValues(detail.minutes, span, detail.durationSeconds);
  const tiles: TileSpec[] = [];
  if (figures.supplyBlockedSeconds !== null) {
    const supplyBlocked = Math.round(figures.supplyBlockedSeconds);
    tiles.push(
      tile("Supply blocked", "Macro", `${supplyBlocked}s`, {
        detail: plural(figures.supplyBlocks, "block"),
        info: "Time spent at the supply cap, below 200 supply.",
        metric: METRICS.supplyBlocked,
        metricValue: compared(supplyBlocked),
      }),
    );
  }
  tiles.push(
    ...macroTiles(detail, span, compared),
    tile("Workers built", "Economy", String(detail.workersBuilt)),
    // A target at 6:00 shows the same count, with its target.
    ...(targets.some((target) => target.minute === WORKERS_AT_6_MINUTE) ? [] : rowTile("Workers at 6:00", METRICS.workersAt6, row)),
    ...targetTiles(detail, targets),
    ...rowTile("Income at 8:00", METRICS.incomeAt8, row, "per minute"),
  );
  if (values.spendingQuotient !== null) {
    tiles.push(
      tile("Spending quotient", "Economy", String(Math.round(values.spendingQuotient)), {
        info: "How well spending keeps up with income; higher is better. Its scale isn't calibrated, so compare it with pros.",
        metric: METRICS.spendingQuotient,
        metricValue: compared(values.spendingQuotient),
      }),
    );
  }
  if (values.averageUnspent !== null) {
    tiles.push(
      tile("Average unspent", "Economy", String(Math.round(values.averageUnspent)), {
        info: "Minerals and gas in the bank, averaged.",
        metric: METRICS.averageUnspent,
        metricValue: compared(values.averageUnspent),
      }),
    );
  }
  for (const [label, seconds, metric] of [
    ["2nd base", detail.secondBaseSeconds, METRICS.secondBase],
    ["3rd base", detail.thirdBaseSeconds, METRICS.thirdBase],
    ["4th base", detail.fourthBaseSeconds, METRICS.fourthBase],
  ] as const) {
    if (seconds !== null) tiles.push(tile(label, "Timings", gameTime(seconds), { metric, metricValue: compared(seconds) }));
  }
  return tiles;
}
