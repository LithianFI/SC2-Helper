import { tick } from "svelte";

/** Keeps a list's place while a game page replaces it: the window scrolls, and the list is gone
 * while the game page shows, so its position has to be put back by hand. */
export function rememberScroll(): () => Promise<void> {
  const top = window.scrollY;
  window.scrollTo({ top: 0 });
  return async () => {
    await tick();
    window.scrollTo({ top });
  };
}
