<script lang="ts">
  import type { GameRow } from "./api";
  import { endedAt, gameTime, percent, seconds } from "./format";
  import TagChips from "./TagChips.svelte";

  let { games, onSelect }: { games: GameRow[]; onSelect: (id: number) => void } = $props();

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

<table>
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
        class:dim={game.kind !== "played"}
        tabindex="0"
        onclick={() => onSelect(game.id)}
        onkeydown={(event) => openOnEnter(event, game.id)}
      >
        <td>{endedAt(game.endedAtUnix)}</td>
        <td>{game.map}</td>
        <td>
          {#if game.kind === "observed"}<span class="tag">observed</span>
          {:else if game.kind === "noOpponent"}<span class="tag">no opponent</span>
          {:else if game.kind === "versusAi"}<span class="tag">vs AI</span>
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
      <tr><td colspan="9" class="empty">No games yet</td></tr>
    {/each}
  </tbody>
</table>

<style>
  table {
    width: 100%;
    border-collapse: collapse;
  }
  th {
    position: sticky;
    top: 0;
    background: var(--panel-solid);
    text-align: left;
    font-size: 11px;
    font-weight: 600;
    letter-spacing: 0.1em;
    text-transform: uppercase;
    color: var(--muted);
    padding: 10px 12px;
    border-bottom: 1px solid var(--border-strong);
  }
  td {
    padding: 6px 12px;
    border-bottom: 1px solid rgba(29, 54, 88, 0.6);
    white-space: nowrap;
  }
  tbody tr {
    box-shadow: inset 2px 0 0 transparent;
  }
  tbody tr:hover,
  tbody tr:focus-visible {
    background: rgba(40, 90, 160, 0.18);
    box-shadow: inset 2px 0 0 var(--accent);
    cursor: pointer;
    outline: none;
  }
  /* Long tag lists cut off; each tag's full evidence is in its tooltip. */
  .tags {
    max-width: 170px;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .num {
    text-align: right;
    font-variant-numeric: tabular-nums;
  }
  .dim {
    color: var(--muted);
  }
  .win {
    color: var(--win);
  }
  .loss {
    color: var(--loss);
  }
  .warn {
    color: var(--warn);
  }
  .tag {
    font-size: 12px;
    color: var(--muted);
    border: 1px solid var(--border);
    border-radius: 3px;
    padding: 0 4px;
  }
  .empty {
    text-align: center;
    color: var(--muted);
    padding: 32px;
  }
</style>
