// Timed reminders: the editable form used by the Builds tab and Settings, and when one is next due.
import type { Reminder } from "./api";
import { gameTime, parseGameTime } from "./format";

/** Mirrors `sc2_live::MIN_EVERY_SECONDS`. */
export const MIN_EVERY_SECONDS = 10;
/** Mirrors `sc2_live::REMINDER_HORIZON_SECONDS`: open repeats stop here. */
const HORIZON_SECONDS = 60 * 60;

/** Text fields as typed; `every`, `until` and `say` empty mean "not set". */
export interface ReminderDraft {
  time: string;
  every: string;
  until: string;
  text: string;
  say: string;
}

export function emptyReminder(time = "1:00"): ReminderDraft {
  return { time, every: "", until: "", text: "", say: "" };
}

export function toReminderDraft(reminder: Reminder): ReminderDraft {
  return {
    time: gameTime(reminder.atSeconds),
    every: reminder.everySeconds === null ? "" : String(reminder.everySeconds),
    until: reminder.untilSeconds === null ? "" : gameTime(reminder.untilSeconds),
    text: reminder.text,
    say: reminder.say ?? "",
  };
}

export function reminderProblem(draft: ReminderDraft): string | null {
  const at = parseGameTime(draft.time);
  if (at === null) return "the time must be m:ss.";
  if (draft.text.trim() === "") return "the text is empty.";
  const every = draft.every.trim();
  if (every !== "" && !(/^\d+$/.test(every) && Number(every) >= MIN_EVERY_SECONDS)) {
    return `"every" must be a whole number of seconds, at least ${MIN_EVERY_SECONDS}.`;
  }
  if (draft.until.trim() === "") return null;
  const until = parseGameTime(draft.until);
  if (until === null) return '"until" must be m:ss.';
  return until < at ? '"until" is before the first time.' : null;
}

/** The first problem in a list, numbered, or null. */
export function remindersProblem(drafts: ReminderDraft[]): string | null {
  const index = drafts.findIndex((draft) => reminderProblem(draft) !== null);
  return index < 0 ? null : `Reminder ${index + 1}: ${reminderProblem(drafts[index])}`;
}

/** Only for drafts without problems (see `remindersProblem`). */
export function toReminder(draft: ReminderDraft): Reminder {
  return {
    atSeconds: parseGameTime(draft.time) ?? 0,
    everySeconds: draft.every.trim() === "" ? null : Number(draft.every),
    untilSeconds: draft.until.trim() === "" ? null : parseGameTime(draft.until),
    text: draft.text.trim(),
    say: draft.say.trim() === "" ? null : draft.say.trim(),
  };
}

/** When the reminder is next due at or after `clock`, or null if it is over. */
export function nextDue(reminder: Reminder, clock: number): number | null {
  const last = Math.min(reminder.untilSeconds ?? HORIZON_SECONDS, HORIZON_SECONDS);
  if (clock <= reminder.atSeconds) return reminder.atSeconds <= last ? reminder.atSeconds : null;
  if (reminder.everySeconds === null) return null;
  const repeats = Math.ceil((clock - reminder.atSeconds) / reminder.everySeconds);
  const next = reminder.atSeconds + repeats * reminder.everySeconds;
  return next <= last ? next : null;
}

/** The soonest reminder due at or after `clock`, with its time. */
export function nextReminder(reminders: Reminder[], clock: number): { reminder: Reminder; atSeconds: number } | null {
  let best: { reminder: Reminder; atSeconds: number } | null = null;
  for (const reminder of reminders) {
    const atSeconds = nextDue(reminder, clock);
    if (atSeconds !== null && (best === null || atSeconds < best.atSeconds)) best = { reminder, atSeconds };
  }
  return best;
}

/** "3:30", "every 45 s from 1:00", "every 60 s, 1:00–6:00". */
export function describeSchedule(reminder: Reminder): string {
  const start = gameTime(reminder.atSeconds);
  if (reminder.everySeconds === null) return start;
  const every = `every ${reminder.everySeconds} s`;
  return reminder.untilSeconds === null
    ? `${every} from ${start}`
    : `${every}, ${start}–${gameTime(reminder.untilSeconds)}`;
}
