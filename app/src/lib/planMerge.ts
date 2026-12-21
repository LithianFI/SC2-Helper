// The shown player's build with a planned build's checks merged in, so the game page shows the
// build once: each step the plan matched carries its planned time and how far off it was.
import type { BuildStepRow, StepCheck } from "./api";

/** Within this many seconds of the plan counts as on time. */
const ON_TIME_SECONDS = 5;
/** Later than this is clearly late. */
const VERY_LATE_SECONDS = 20;
/** Checks and build rows take their starts from the same calculation, so a match is exact; this
 * only absorbs float noise. */
const SAME_START_SECONDS = 0.01;
/** Repeats of an item started within this long of the first are one row ("Zergling ×4"): larva
 * pairs, warp-ins, a round of queued units. */
const GROUP_SECONDS = 2;

export type PlanTone = "ok" | "early" | "late" | "bad";

export interface PlanMark {
  plannedSeconds: number;
  plannedSupply: number | null;
  /** "+3s", "on time", "missed". */
  difference: string;
  tone: PlanTone;
  /** "1 of 2" when the step asked for more than were made in time. */
  partial: string | null;
}

/** A build step, with its plan step if one matched it; or a plan step no build step stands for
 * (missed, or not among the rows), at its actual time or else its planned one. */
export type MergedRow =
  | {
      kind: "step";
      /** The first of `count` repeats. */
      step: BuildStepRow;
      plan: PlanMark | null;
      count: number;
      /** When the last repeat finished, if later than the first. */
      lastFinishedSeconds: number | null;
    }
  | { kind: "plan"; seconds: number; text: string; plan: PlanMark };

/** How far off the plan a checked step was; null for steps the plan can't check. */
export function planMark(check: StepCheck): PlanMark | null {
  if (!check.isChecked) return null;
  const partial = check.found > 0 && check.found < check.count ? `${check.found} of ${check.count}` : null;
  const base = { plannedSeconds: check.plannedSeconds, plannedSupply: check.plannedSupply, partial };
  if (check.actualSeconds === null) return { ...base, difference: "missed", tone: "bad" };
  const seconds = Math.round(check.actualSeconds - check.plannedSeconds);
  const difference = seconds === 0 ? "on time" : `${seconds > 0 ? "+" : "−"}${Math.abs(seconds)}s`;
  return { ...base, difference, tone: toneOf(seconds) };
}

function toneOf(secondsLate: number): PlanTone {
  if (secondsLate > VERY_LATE_SECONDS) return "bad";
  if (secondsLate > ON_TIME_SECONDS) return "late";
  if (secondsLate < -ON_TIME_SECONDS) return "early";
  return "ok";
}

/** `steps` in their order, plan steps no row stands for slotted in by time. Steps the plan can't
 * check (e.g. Chrono Boosts) are left out: the build shows the casts themselves. */
export function mergePlan(steps: BuildStepRow[], checks: StepCheck[]): MergedRow[] {
  const marks = new Map<number, PlanMark>();
  const unmatched: Extract<MergedRow, { kind: "plan" }>[] = [];
  for (const check of checks) {
    const mark = planMark(check);
    if (mark === null) continue;
    const index = check.actualSeconds === null ? -1 : matchingStep(steps, check, marks);
    if (index === -1) {
      unmatched.push({ kind: "plan", seconds: check.actualSeconds ?? check.plannedSeconds, text: check.text, plan: mark });
    } else {
      marks.set(index, mark);
    }
  }
  const rows: MergedRow[] = steps.map((step, index) => stepRow(step, marks.get(index) ?? null));
  return insertByTime(rows, unmatched);
}

export function stepRow(step: BuildStepRow, plan: PlanMark | null = null): MergedRow {
  return { kind: "step", step, plan, count: 1, lastFinishedSeconds: null };
}

/** Folds each run of the same item started close together into its first row. Chrono Boosts stay
 * one per row (their names say on what), and a run never joins two plan marks. */
export function groupRepeats(rows: MergedRow[]): MergedRow[] {
  const grouped: MergedRow[] = [];
  for (const row of rows) {
    const last = grouped[grouped.length - 1];
    if (last?.kind === "step" && row.kind === "step" && isRepeat(last, row)) {
      grouped[grouped.length - 1] = {
        ...last,
        plan: last.plan ?? row.plan,
        count: last.count + 1,
        lastFinishedSeconds: laterFinish(last, row.step.finishedSeconds),
      };
    } else {
      grouped.push(row);
    }
  }
  return grouped;
}

type StepRow = Extract<MergedRow, { kind: "step" }>;

function isRepeat(group: StepRow, row: StepRow): boolean {
  return (
    row.step.kind !== "chrono" &&
    row.step.kind === group.step.kind &&
    row.step.name === group.step.name &&
    row.step.seconds - group.step.seconds <= GROUP_SECONDS &&
    (group.plan === null || row.plan === null)
  );
}

function laterFinish(group: StepRow, finished: number | null): number | null {
  const first = group.step.finishedSeconds;
  if (finished === null || first === null) return group.lastFinishedSeconds;
  const latest = Math.max(group.lastFinishedSeconds ?? first, finished);
  return Math.round(latest) > Math.round(first) ? latest : null;
}

/** The first free non-Chrono row starting when the check's first item did, preferring one whose
 * name the plan's text contains. */
function matchingStep(steps: BuildStepRow[], check: StepCheck, taken: Map<number, PlanMark>): number {
  const text = normalized(check.text);
  const candidates = steps
    .map((step, index) => ({ step, index }))
    .filter(
      ({ step, index }) =>
        !taken.has(index) &&
        step.kind !== "chrono" &&
        Math.abs(step.seconds - (check.actualSeconds ?? Number.NaN)) <= SAME_START_SECONDS,
    );
  const named = candidates.find(({ step }) => text.includes(normalized(step.name)));
  return (named ?? candidates[0])?.index ?? -1;
}

const normalized = (name: string) => name.toLowerCase().replace(/[^a-z0-9]/g, "");

const rowSeconds = (row: MergedRow) => (row.kind === "step" ? row.step.seconds : row.seconds);

/** Each extra row goes before the first row that starts after it. */
function insertByTime(rows: MergedRow[], extra: MergedRow[]): MergedRow[] {
  const merged = [...rows];
  for (const row of [...extra].sort((a, b) => rowSeconds(a) - rowSeconds(b))) {
    const at = merged.findIndex((existing) => rowSeconds(existing) > rowSeconds(row));
    merged.splice(at === -1 ? merged.length : at, 0, row);
  }
  return merged;
}

/** Index of the last row started by `seconds`, or -1 before the first. */
export function lastStartedIndex(rows: MergedRow[], seconds: number): number {
  let last = -1;
  rows.forEach((row, index) => {
    if (rowSeconds(row) <= seconds) last = index;
  });
  return last;
}

export { rowSeconds };
