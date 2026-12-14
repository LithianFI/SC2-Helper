<script lang="ts">
  import type { Snippet } from "svelte";
  import type { GameRow } from "./api";
  import { endedAt, gameTime, percent, seconds } from "./format";
  import TagChips from "./TagChips.svelte";

  /** `empty`: what to say when there are no games, which depends on why. */
  let { games, onSelect, empty }: { games: GameRow[]; onSelect: (id: number) => void; empty: Snippet } = $props();

  function openOnEnter(event: KeyboardEvent, id: number) {
    if (event.key === "Enter") onSelect(id);
  }

  // Where a value starts to deserve attention. Rough guides, not benchmarks.
  const SUPPLY_BLOCKED_WARN_SECONDS = 30;
  const CHRONO_USED_WARN_PERCENT = 50;
  const INJECT_UPTIME_WARN_PERCENT = 50;

  /** Chrono for Protoss, inject for Zerg: one column, as there is no room for two. */
  function macroWarning(game: GameRow): boolean {
    if (game.chronoUsedPercent !== null) return game.chronoUsedPercent < CHRONO_USED_WARN_PERCENT;
    return game.injectUptimePercent !== null && game.injectUptimePercent < INJECT_UPTIME_WARN_PERCENT;
  }
  const PROBE_IDLE_WARN_PERCENT = 25;
</script>

<table class="data-table">
  <thead>
    <tr>
      <th>Date</th>
      <th>Map</th>
      <th>Matchup</th>
      <th>Result</th>
      <th title="Hover a tag for the evidence">Opponent opening</th>
      <th class="num">Length</th>
      <th class="num" title="Time at supply cap (below 200)">Supply blocked</th>
      <th class="num" title="Protoss: Chrono Boosts used out of those available. Zerg: Hatchery time under inject, first 10 minutes">Chrono / inject</th>
      <th class="num" title="Nexus time not making Probes, below 70 workers">Probe idle</th>
    </tr>
  </thead>
  <tbody>
    {#each games as game (game.id)}
      <tr
        class="clickable"
        class:dim={game.kind !== "played"}
        tabindex="0"
        onclick={() => onSelect(game.id)}
        onkeydown={(event) => openOnEnter(event, game.id)}
      >
        <td>{endedAt(game.endedAtUnix)}</td>
        <td>{game.map}</td>
        <td>
          {#if game.kind === "observed"}<span class="chip muted">observed</span>
          {:else if game.kind === "noOpponent"}<span class="chip muted">no opponent</span>
          {:else if game.kind === "versusAi"}<span class="chip muted">vs AI</span>
          {:else}{game.matchup ?? "–"}{/if}
        </td>
        <td class={game.result?.toLowerCase()}>{game.result ?? "–"}</td>
        <td class="tags"><TagChips tags={game.tags.filter((tag) => !tag.isOwn)} /></td>
        <td class="num">{gameTime(game.durationSeconds)}</td>
        <td class="num" class:warn={(game.supplyBlockedSeconds ?? 0) > SUPPLY_BLOCKED_WARN_SECONDS}>
          {seconds(game.supplyBlockedSeconds)}
        </td>
        <td class="num" class:warn={macroWarning(game)}>
          {percent(game.chronoUsedPercent ?? game.injectUptimePercent)}
        </td>
        <td class="num" class:warn={(game.probeIdlePercent ?? 0) > PROBE_IDLE_WARN_PERCENT}>
          {percent(game.probeIdlePercent)}
        </td>
      </tr>
    {:else}
      <tr><td colspan="9" class="empty">{@render empty()}</td></tr>
    {/each}
  </tbody>
</table>

<style>
  th {
    position: sticky;
    top: 0;
    background: var(--panel-solid);
    padding: 10px 12px;
    border-bottom: 1px solid var(--border-strong);
  }
  td {
    padding: 6px 12px;
    white-space: nowrap;
  }
  /* Long tag lists cut off; each tag's full evidence is in its tooltip. */
  .tags {
    max-width: 170px;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .dim {
    color: var(--muted);
  }
  .empty {
    text-align: center;
    color: var(--muted);
    padding: 32px;
  }
</style>
