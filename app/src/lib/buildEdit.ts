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
}

export interface BuildDraft {
  name: string;
  notes: string;
  /** Empty means any map. */
  maps: string[];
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
  return { time, supply: "", text: "", say: "", unit: "", count: "" };
}

export function toDraft(build: Build): BuildDraft {
  return {
    name: build.name,
    notes: build.notes ?? "",
    maps: [...build.maps],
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
      };
    }),
    reminders: build.reminders.map(toReminderDraft),
  };
}

/** Why the draft can't be saved, or null if it can. */
export function draftProblem(draft: BuildDraft): string | null {
  if (draft.name.trim() === "") return "The build needs a name.";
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
    steps: draft.steps.map((step) => ({
      atSeconds: parseGameTime(step.time) ?? 0,
      text: step.text,
      say: step.say,
      unit: step.unit,
      count: step.count.trim() === "" ? splitCount(step.text)[1] : Number(step.count),
      supply: step.supply.trim() === "" ? null : Number(step.supply),
    })),
    reminders: draft.reminders.map(toReminder),
  };
}
