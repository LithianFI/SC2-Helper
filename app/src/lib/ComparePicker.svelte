<script lang="ts">
  import { open } from "@tauri-apps/plugin-dialog";
  import type { GameRef, GameRow } from "./api";
  import { endedAt, gameTime } from "./format";
  import ErrorNote from "./ErrorNote.svelte";
  import { describeFailure, type Failure } from "./errors";

  /** Picks the game to compare the open one with: one of `games` (the owner's, newest first),
   * the same matchup's first, or a replay file. `currentId` is the open game's, left out. */
  let {
    games,
    currentId,
    matchup,
    onPick,
    onClose,
  }: {
    games: GameRow[];
    currentId: number | null;
    matchup: string;
    onPick: (game: GameRef) => void;
    onClose: () => void;
  } = $props();

  /** Enough to find a recent game; older ones can be opened from the Games tab. */
  const SHOWN_GAMES = 30;

  let pickError = $state<Failure | null>(null);

  const choices = $derived(
    games
      .filter((game) => game.kind === "played" && game.id !== currentId)
      .slice(0, SHOWN_GAMES)
      // Stable: newest first within each group.
      .sort((first, second) => Number(second.matchup === matchup) - Number(first.matchup === matchup)),
  );

  async function chooseFile() {
    try {
      const path = await open({ filters: [{ name: "StarCraft II replay", extensions: ["SC2Replay"] }] });
      if (path !== null) onPick({ file: path });
    } catch (error) {
      pickError = describeFailure("Could not open the file picker.", error);
    }
  }
</script>

<section class="panel picker" aria-label="Game to compare with">
  <div class="head">
    <h3 class="heading">Compare with</h3>
    <button onclick={chooseFile}>Replay file…</button>
    <button class="end" onclick={onClose}>Cancel</button>
  </div>
  {#if pickError}<ErrorNote failure={pickError} />{/if}
  {#if choices.length === 0}
    <p class="muted">No other played games; pick a replay file instead.</p>
  {:else}
    <div class="list">
      <table class="data-table">
        <tbody>
          {#each choices as game (game.id)}
            <tr
              class="clickable"
              tabindex="0"
              onclick={() => onPick({ stored: game.id })}
              onkeydown={(event) => event.key === "Enter" && onPick({ stored: game.id })}
            >
              <td class="nowrap">{endedAt(game.endedAtUnix)}</td>
              <td>{game.map}</td>
              <td>{game.matchup ?? "–"} <span class="muted">{game.opponentNames.join(", ")}</span></td>
              <td class={game.result?.toLowerCase()}>{game.result ?? "–"}</td>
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
