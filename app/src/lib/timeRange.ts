// Which part of a game the figures cover (whole game, early/mid/late, or minutes), and the
// figures over it, summed from the game's per-minute rows before ratios are taken.
import type { GamePhases, GameRecord, GameRow, GameTime, MinuteRow, WorkerTarget } from "./api";
import { hitPercent, targetResults } from "./workerTargets";

/** Minutes `[from, to)`; `to` null runs to the end of the game. */
export interface MinuteSpan {
  from: number;
  to: number | null;
}

export const WHOLE_GAME: MinuteSpan = { from: 0, to: null };

export function minuteSpan(time: GameTime, phases: GamePhases): MinuteSpan {
  switch (time.kind) {
    case "whole":
      return WHOLE_GAME;
    case "early":
      return { from: 0, to: phases.midFromMinute };
    case "mid":
      return { from: phases.midFromMinute, to: phases.lateFromMinute };
    case "late":
      return { from: phases.lateFromMinute, to: null };
    case "custom":
      return { from: time.fromMinute, to: time.toMinute };
  }
}

/** The game's minutes within the span. */
function minutesIn(minutes: MinuteRow[], span: MinuteSpan): MinuteRow[] {
  return minutes.slice(span.from, span.to ?? undefined);
}

const PERCENT = 100;

const ratioPercent = (part: number, whole: number) => (whole > 0 ? (part / whole) * PERCENT : null);

/** Sums `value` over the minutes that have it; null if none do. */
function sumOf(minutes: MinuteRow[], value: (minute: MinuteRow) => number | null): number | null {
  let total: number | null = null;
  for (const minute of minutes) {
    const item = value(minute);
    if (item !== null) total = (total ?? 0) + item;
  }
  return total;
}

// Spending quotient (Do et al., used by sc2reader and others): rates spending against income,
// independent of game length. Roughly 60–80 for most ladder players, 100+ for pros.
const SQ_SCALE = 35;
const SQ_INCOME_FACTOR = 0.00137;
const SQ_OFFSET = 240;

export function spendingQuotient(averageIncome: number, averageUnspent: number): number {
  // ln is undefined at 0; a bank that never rose above 1 is as good as spending gets.
  return SQ_SCALE * (SQ_INCOME_FACTOR * averageIncome - Math.log(Math.max(averageUnspent, 1))) + SQ_OFFSET;
}

/** Everything the game page shows about a span, beyond what the list shows. */
export interface SpanFigures {
  supplyBlockedSeconds: number | null;
  supplyBlocks: number;
  chrono: { casts: number; available: number; wasted: number } | null;
  probeIdleSeconds: number | null;
  inject: { injects: number; injectedSeconds: number; possibleSeconds: number } | null;
  larvaIdleSeconds: number | null;
  /** Per-minute averages of the regular stats snapshots. */
  averageUnspent: number | null;
  averageIncome: number | null;
}

/** Figures over `span`; all null when the game has no minutes in it. */
export function spanFigures(minutes: MinuteRow[], span: MinuteSpan): SpanFigures {
  const inSpan = minutesIn(minutes, span);
  const snapshots = sumOf(inSpan, (minute) => minute.snapshots) ?? 0;
  const casts = sumOf(inSpan, (minute) => minute.chrono?.casts ?? null);
  const injects = sumOf(inSpan, (minute) => minute.inject?.injects ?? null);
  return {
    supplyBlockedSeconds: sumOf(inSpan, (minute) => minute.supplyBlockedSeconds),
    supplyBlocks: sumOf(inSpan, (minute) => minute.supplyBlocks) ?? 0,
    chrono:
      casts === null
        ? null
        : {
            casts,
            available: sumOf(inSpan, (minute) => minute.chrono?.available ?? null) ?? 0,
            wasted: sumOf(inSpan, (minute) => minute.chrono?.wasted ?? null) ?? 0,
          },
    probeIdleSeconds: sumOf(inSpan, (minute) => minute.probes?.idleSeconds ?? null),
    inject:
      injects === null
        ? null
        : {
            injects,
            injectedSeconds: sumOf(inSpan, (minute) => minute.inject?.injectedSeconds ?? null) ?? 0,
            possibleSeconds: sumOf(inSpan, (minute) => minute.inject?.possibleSeconds ?? null) ?? 0,
          },
    larvaIdleSeconds: sumOf(inSpan, (minute) => minute.larvae?.idleSeconds ?? null),
    averageUnspent: snapshots > 0 ? (sumOf(inSpan, (minute) => minute.unspentTotal) ?? 0) / snapshots : null,
    averageIncome: snapshots > 0 ? (sumOf(inSpan, (minute) => minute.incomeTotal) ?? 0) / snapshots : null,
  };
}

/** Idle time out of possible time, as a percentage, over the span. */
function idlePercent(inSpan: MinuteRow[], idle: (minute: MinuteRow) => { idleSeconds: number; possibleSeconds: number } | null) {
  const idleSeconds = sumOf(inSpan, (minute) => idle(minute)?.idleSeconds ?? null);
  const possibleSeconds = sumOf(inSpan, (minute) => idle(minute)?.possibleSeconds ?? null);
  return idleSeconds === null || possibleSeconds === null ? null : ratioPercent(idleSeconds, possibleSeconds);
}

/** The figures a game row carries over `span`; worker targets are at set times, so not among them. */
export type SpanValues = Omit<GameRow, keyof GameRecord | "workerTargetsHitPercent">;

export function spanValues(minutes: MinuteRow[], span: MinuteSpan, durationSeconds: number): SpanValues {
  const inSpan = minutesIn(minutes, span);
  const figures = spanFigures(minutes, span);
  const seconds = spanSeconds(span, durationSeconds);
  const armyLost = sumOf(inSpan, (minute) => minute.armyLost) ?? 0;
  return {
    supplyBlockedSeconds: figures.supplyBlockedSeconds,
    chronoUsedPercent: figures.chrono && ratioPercent(figures.chrono.casts, figures.chrono.available),
    injectUptimePercent: figures.inject && ratioPercent(figures.inject.injectedSeconds, figures.inject.possibleSeconds),
    probeIdlePercent: idlePercent(inSpan, (minute) => minute.probes),
    larvaIdlePercent: idlePercent(inSpan, (minute) => minute.larvae),
    spendingQuotient:
      figures.averageIncome === null || figures.averageUnspent === null
        ? null
        : spendingQuotient(figures.averageIncome, figures.averageUnspent),
    averageUnspent: figures.averageUnspent,
    averageIncome: figures.averageIncome,
    apm: seconds > 0 && inSpan.length > 0 ? ((sumOf(inSpan, (minute) => minute.actions) ?? 0) / seconds) * SECONDS_PER_MINUTE : null,
    armyTrade: armyLost > 0 ? (sumOf(inSpan, (minute) => minute.armyKilled) ?? 0) / armyLost : null,
  };
}

const SECONDS_PER_MINUTE = 60;

/** How much of the game falls in the span; the game's last minute is usually partial. */
function spanSeconds(span: MinuteSpan, durationSeconds: number): number {
  const end = span.to === null ? durationSeconds : Math.min(span.to * SECONDS_PER_MINUTE, durationSeconds);
  return Math.max(end - span.from * SECONDS_PER_MINUTE, 0);
}

/** The game's row over `span`, compared with its matchup's worker targets. */
export function toRow(record: GameRecord, span: MinuteSpan, workerTargets: WorkerTarget[]): GameRow {
  return {
    ...record,
    ...spanValues(record.minutes, span, record.durationSeconds),
    workerTargetsHitPercent: hitPercent(targetResults(record.minutes, record.durationSeconds, workerTargets)),
  };
}
