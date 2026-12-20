// A moment of the game shared by the game page's game state and its time charts: they mark it,
// and a click on them moves it. Pages without one (Compare, My stats) leave the charts unmarked.
import { getContext, setContext } from "svelte";

export interface TimeCursor {
  seconds: number;
}

const KEY = Symbol("time-cursor");

/** For the page that owns the cursor; `cursor` should be `$state` so markers follow it. */
export function provideTimeCursor(cursor: TimeCursor): void {
  setContext(KEY, cursor);
}

/** For a page opened inside one with a cursor (Compare inside a game page) whose charts aren't about
 * that moment. */
export function hideTimeCursor(): void {
  setContext(KEY, null);
}

/** The page's cursor, or null outside a page with one. */
export function useTimeCursor(): TimeCursor | null {
  return getContext<TimeCursor | null | undefined>(KEY) ?? null;
}
