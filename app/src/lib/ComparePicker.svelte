<script lang="ts">
  import { open } from "@tauri-apps/plugin-dialog";
  import { listReferenceGames, type GameRef, type GameRow, type OpeningTag, type ReferenceGame } from "./api";
  import { endedAt, gameTime } from "./format";
  import ErrorNote from "./ErrorNote.svelte";
  import { describeFailure, type Failure } from "./errors";

  /** Picks the game to compare the open one with: one of `games` (the owner's, newest first),
   * a pro game of the same matchup, or a replay file. Games sharing an opening with the open
   * one come first. `currentId` is the open game's, left out. */
  let {
    games,
    currentId,
    matchup,
    openings,
    onPick,
    onClose,
  }: {
    games: GameRow[];
    currentId: number | null;
    matchup: string;
    /** The open game's own opening tags. */
    openings: string[];
    /** `playerId` null: the compare page picks the view. */
    onPick: (game: GameRef, playerId: number | null) => void;
    onClose: () => void;
  } = $props();

  /** Enough to find a recent game; older ones can be opened from the Games tab. */
  const SHOWN_GAMES = 30;

  type Source = "own" | "pro";
  let source = $state<Source>("own");
  let pickError = $state<Failure | null>(null);
  let proGames = $state<ReferenceGame[] | null>(null);

  const ownChoices = $derived(
    games
      .filter((game) => game.kind === "played" && game.id !== currentId)
      .slice(0, SHOWN_GAMES)
      // Stable: newest first within each group.
      .sort((first, second) => rank(second.matchup, second.tags) - rank(first.matchup, first.tags)),
  );
  // One row per player of the matchup, so a mirror lists both players.
  const proChoices = $derived(
    (proGames ?? [])
      .flatMap((game) =>
        game.players.filter((player) => player.matchup === matchup).map((player) => ({ game, player })),
      )
      .sort((first, second) => rank(matchup, second.player.tags) - rank(matchup, first.player.tags)),
  );

  /** Same matchup first, then a shared opening. */
  function rank(gameMatchup: string | null, tags: OpeningTag[]): number {
    const isSameOpening = tags.some((tag) => tag.isOwn && openings.includes(tag.name));
    return Number(gameMatchup === matchup) * 2 + Number(isSameOpening);
  }

  function ownTags(tags: OpeningTag[]): string {
    return tags
      .filter((tag) => tag.isOwn)
      .map((tag) => tag.name)
      .join(", ");
  }

  async function showPro() {
    source = "pro";
    if (proGames !== null) return;
    try {
      proGames = await listReferenceGames();
    } catch (error) {
      pickError = describeFailure("Could not load the pro games.", error);
    }
  }

  async function chooseFile() {
    try {
      const path = await open({ filters: [{ name: "StarCraft II replay", extensions: ["SC2Replay"] }] });
      if (path !== null) onPick({ file: path }, null);
    } catch (error) {
      pickError = describeFailure("Could not open the file picker.", error);
    }
  }

  function onEnter(event: KeyboardEvent, pick: () => void) {
    if (event.key === "Enter") pick();
  }
</script>

<section class="panel picker" aria-label="Game to compare with">
  <div class="head">
    <h3 class="heading">Compare with</h3>
    <div class="tab-strip" role="tablist">
      <button role="tab" class:active={source === "own"} aria-selected={source === "own"} onclick={() => (source = "own")}
        >Your games</button
      >
      <button role="tab" class:active={source === "pro"} aria-selected={source === "pro"} onclick={showPro}
        >Pro games</button
      >
    </div>
    <button onclick={chooseFile}>Replay file…</button>
    <button class="end" onclick={onClose}>Cancel</button>
  </div>
  {#if pickError}<ErrorNote failure={pickError} />{/if}

  {#if source === "own"}
    {#if ownChoices.length === 0}
      <p class="muted">No other played games; pick a replay file instead.</p>
    {:else}
      <div class="list">
        <table class="data-table">
          <tbody>
            {#each ownChoices as game (game.id)}
              {@const pick = () => onPick({ stored: game.id }, null)}
              <tr class="clickable" tabindex="0" onclick={pick} onkeydown={(event) => onEnter(event, pick)}>
                <td class="nowrap">{endedAt(game.endedAtUnix)}</td>
                <td>{game.map}</td>
                <td>{game.matchup ?? "–"} <span class="muted">{game.opponentNames.join(", ")}</span></td>
                <td class="muted">{ownTags(game.tags)}</td>
                <td class={game.result?.toLowerCase()}>{game.result ?? "–"}</td>
                <td class="muted">{gameTime(game.durationSeconds)}</td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    {/if}
  {:else if proGames === null}
    {#if !pickError}<p class="muted">Loading…</p>{/if}
  {:else if proChoices.length === 0}
    <p class="muted">No pro games in {matchup}; add pro replays on the Benchmarks tab.</p>
  {:else}
    <div class="list">
      <table class="data-table">
        <tbody>
          {#each proChoices as { game, player } (`${game.id}:${player.playerId}`)}
            {@const pick = () => onPick({ stored: game.id }, player.playerId)}
            <tr class="clickable" tabindex="0" onclick={pick} onkeydown={(event) => onEnter(event, pick)}>
              <td class="nowrap">{endedAt(game.endedAtUnix)}</td>
              <td>{game.map}</td>
              <td>{player.name} <span class="muted">{player.matchup}</span></td>
              <td class="muted">{ownTags(player.tags)}</td>
              <td class={player.result.toLowerCase()}>{player.result}</td>
              <td class="muted">{gameTime(game.durationSeconds)}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  {/if}
</section>

<style>
  .picker {
    padding: var(--space-3) var(--space-4);
    margin-bottom: var(--space-3);
  }
  .head {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    margin-bottom: var(--space-2);
  }
  .head h3 {
    margin: 0;
  }
  .end {
    margin-left: auto;
  }
  .list {
    max-height: 320px;
    overflow-y: auto;
  }
</style>
