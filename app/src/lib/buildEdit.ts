// The Builds tab's editable form of a build, and the conversions to and from it.
import type { Build, BuildEdit } from "./api";
import { gameTime, parseGameTime } from "./format";
import { remindersProblem, toReminder, toReminderDraft, type ReminderDraft } from "./reminders";

/** Text fields as typed; `unit` and `count` empty mean "from the text", as in the files;
 * `supply` empty means none. */
export interface StepDraft {
  time: string;
  supply: string;
  text: string;
  say: string;
  unit: string;
  count: string;
  /** Spoken as a cue; a silent step is still shown and checked. */
  speak: boolean;
}

export interface BuildDraft {
  name: string;
  notes: string;
  /** Empty means any map. */
  maps: string[];
  /** m:ss as typed; empty means steps are spoken all game. */
  speakUntil: string;
  steps: StepDraft[];
  reminders: ReminderDraft[];
}

/** "Gateway ×3" → ["Gateway", 3]; mirrors the build-file parser in `sc2-live`. */
export function splitCount(text: string): [string, number] {
  const trimmed = text.trim();
  const match = /^(.*\S)\s+[×x](\d+)$/.exec(trimmed);
  return match ? [match[1], Number(match[2])] : [trimmed, 1];
}

/** Lower case without spaces or punctuation, as the checker compares names. */
export function normalizeName(name: string): string {
  return name.toLowerCase().replace(/[^a-z0-9]/g, "");
}

/** What the step is checked against. */
export function effectiveUnit(step: StepDraft): string {
  return step.unit.trim() || splitCount(step.text)[0];
}

export function emptyStep(time = "0:00"): StepDraft {
  return { time, supply: "", text: "", say: "", unit: "", count: "", speak: true };
}

export function toDraft(build: Build): BuildDraft {
  return {
    name: build.name,
    notes: build.notes ?? "",
    maps: [...build.maps],
    speakUntil: build.speakUntilSeconds === null ? "" : gameTime(build.speakUntilSeconds),
    steps: build.steps.map((step) => {
      const [textUnit, textCount] = splitCount(step.text);
      return {
        time: gameTime(step.atSeconds),
        supply: step.supply === null ? "" : String(step.supply),
        text: step.text,
        say: step.say ?? "",
        // Shown empty when they only repeat the text, so editing the text keeps them in step.
        unit: step.unit === textUnit ? "" : step.unit,
        count: step.count === textCount ? "" : String(step.count),
        speak: step.speak,
      };
    }),
    reminders: build.reminders.map(toReminderDraft),
  };
}

/** Why the draft can't be saved, or null if it can. */
export function draftProblem(draft: BuildDraft): string | null {
  if (draft.name.trim() === "") return "The build needs a name.";
  if (draft.speakUntil.trim() !== "" && parseGameTime(draft.speakUntil) === null)
    return "“Speak steps until” must be m:ss, or empty for all game.";
  const index = draft.steps.findIndex((step) => stepProblem(step) !== null);
  if (index >= 0) return `Step ${index + 1}: ${stepProblem(draft.steps[index])}`;
  return remindersProblem(draft.reminders);
}

export function stepProblem(step: StepDraft): string | null {
  if (parseGameTime(step.time) === null) return "the time must be m:ss.";
  if (step.text.trim() === "") return "the text is empty.";
  if (step.count.trim() !== "" && !/^[1-9]\d*$/.test(step.count.trim())) return "the count must be a whole number of 1 or more.";
  if (step.supply.trim() !== "" && !isSupply(step.supply.trim())) return `the supply must be a whole number up to ${MAX_SUPPLY}.`;
  return null;
}

/** The game's supply limit. */
const MAX_SUPPLY = 200;

function isSupply(text: string): boolean {
  return /^\d+$/.test(text) && Number(text) <= MAX_SUPPLY;
}

/** Only for a draft without problems (see `draftProblem`). */
export function toEdit(draft: BuildDraft): BuildEdit {
  return {
    name: draft.name,
    notes: draft.notes,
    maps: draft.maps,
    speakUntilSeconds: draft.speakUntil.trim() === "" ? null : parseGameTime(draft.speakUntil),
    steps: draft.steps.map((step) => ({
      atSeconds: parseGameTime(step.time) ?? 0,
      text: step.text,
      say: step.say,
      unit: step.unit,
      count: step.count.trim() === "" ? splitCount(step.text)[1] : Number(step.count),
      supply: step.supply.trim() === "" ? null : Number(step.supply),
      speak: step.speak,
    })),
    reminders: draft.reminders.map(toReminder),
  };
}

/** Moves the steps at or after `fromSeconds` by `bySeconds` (never before 0:00), e.g. when an
 * early timing changes. Steps whose time doesn't parse stay as typed. */
export function shiftSteps(steps: StepDraft[], fromSeconds: number, bySeconds: number): StepDraft[] {
  return steps.map((step) => {
    const seconds = parseGameTime(step.time);
    if (seconds === null || seconds < fromSeconds) return step;
    return { ...step, time: gameTime(Math.max(0, seconds + bySeconds)) };
  });
}

export interface PastedSteps {
  steps: StepDraft[];
  /** 1-based numbers of non-empty lines with no m:ss time, which can't be cues. */
  skippedLines: number[];
}

/** "14  0:18  Pylon": optional supply, a time, then the step, as build order sites list them. */
const PASTED_LINE = /^\s*(?:(\d{1,3})\s+)?(\d{1,2}:\d{2})\s+(.+?)\s*$/;
/** Notes in brackets ("(Chrono Boost)") aren't part of what the step makes. */
const BRACKETED = /\s*[([][^)\]]*[)\]]/g;

/** Steps from pasted text, one per line. Tabs and runs of spaces separate the columns. */
export function parsePastedSteps(text: string): PastedSteps {
  const steps: StepDraft[] = [];
  const skippedLines: number[] = [];
  text.split(/\r?\n/).forEach((line, index) => {
    if (line.trim() === "") return;
    const match = PASTED_LINE.exec(line.replace(/\t/g, " "));
    const stepText = match?.[3].replace(BRACKETED, "").replace(/\s+/g, " ").trim();
    if (!match || !stepText || parseGameTime(match[2]) === null) {
      skippedLines.push(index + 1);
      return;
    }
    steps.push({ ...emptyStep(match[2]), supply: match[1] ?? "", text: stepText });
  });
  return { steps, skippedLines };
}

/** Whether Live speaks the step: marked to speak, and not after the build's "speak until". */
export function isSpoken(step: StepDraft, speakUntil: string): boolean {
  if (!step.speak) return false;
  const until = parseGameTime(speakUntil);
  const seconds = parseGameTime(step.time);
  return until === null || seconds === null || seconds <= until;
}
