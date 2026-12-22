// Sends the latest game's card to the stream when a new 1v1 has just been played.
import { showStreamCard, streamStatus } from "./api";
import { isOneVsOne } from "./filters";
import type { Recap } from "./recap";
import { streamCardPng } from "./streamCard";

/** Older games don't get a card, e.g. after a big re-import. */
const STREAM_CARD_MAX_AGE_SECONDS = 10 * 60;

/** The game the last card was for, or seen first: the latest game when the app opens isn't new. */
let lastGameId: number | null = null;

/** Call whenever the recap changes. */
export async function streamNewGame(recap: Recap | null, nowUnix: number): Promise<void> {
  if (!recap || recap.game.id === lastGameId) return;
  const isFirstSeen = lastGameId === null;
  lastGameId = recap.game.id;
  if (isFirstSeen || !isStreamable(recap, nowUnix)) return;
  const { settings, address } = await streamStatus();
  if (address === null) return;
  await showStreamCard(await streamCardPng(recap, settings), false);
}

function isStreamable(recap: Recap, nowUnix: number): boolean {
  const { game } = recap;
  const isRecent = nowUnix - game.endedAtUnix <= STREAM_CARD_MAX_AGE_SECONDS;
  return isRecent && game.kind === "played" && game.matchup !== null && isOneVsOne(game.matchup);
}

/** "Send test card": the latest game's card at once. */
export async function streamTestCard(recap: Recap): Promise<boolean> {
  const { settings } = await streamStatus();
  return showStreamCard(await streamCardPng(recap, settings), true);
}
