<script lang="ts">
  import type { Snippet } from "svelte";
  import type { GameRow } from "./api";
  import { endedAt, gameTime, percent, seconds } from "./format";
  import Info from "./Info.svelte";
  import TagChips from "./TagChips.svelte";
  import { METRICS, benchmarkLookup, type TrendMetric } from "./trends";
  import { FLAG_NOTE, flagReason as reasonFor } from "./flags";

  /** `proRows` set what counts as worse than usual; `empty`: what to say when there are no games. */
  let {
    games,
    proRows,
    onSelect,
    empty,
  }: { games: GameRow[]; proRows: GameRow[]; onSelect: (id: number) => void; empty: Snippet } = $props();

  function openOnEnter(event: KeyboardEvent, id: number) {
    if (event.key === "Enter") onSelect(id);
  }

  const proBenchmark = $derived(benchmarkLookup(proRows));
  const flagReason = (game: GameRow, metric: TrendMetric) => reasonFor(game, metric, proBenchmark);

  /** Chrono for Protoss, inject for Zerg: one column, as there is no room for two. */
  const macroMetric = (game: GameRow) =>
    game.chronoUsedPercent !== null ? METRICS.chronoUsed : METRICS.injectUptime;
  /** Town hall idle for Protoss and Terran, idle larva for Zerg, likewise. */
  const idleMetric = (game: GameRow) => (game.larvaIdlePercent !== null ? METRICS.larvaIdle : METRICS.nexusIdle);
</script>

{#snippet figure(text: string, reason: string | null)}
  <td class="num" class:warn={reason !== null} title={reason}>
    {text}{#if reason}<span class="flag" role="img" aria-label={reason}>⚠&#xFE0E;</span>{/if}
  </td>
{/snippet}

<table class="data-table">
  <thead>
    <tr>
      <th>Date</th>
      <th>Map</th>
      <th>Matchup</th>
      <th>Opponent</th>
      <th>Result</th>
      <th>
        Your <span class="nowrap">opening<Info
          label="Your opening"
          text="What you opened with, read from the replay. Hover a tag for what it is based on."
        /></span>
      </th>
      <th>
        Opponent <span class="nowrap">opening<Info
          label="Opponent opening"
          text="What the opponent opened with, read from the replay. Hover a tag for what it is based on."
        /></span>
      </th>
      <th class="num">Length</th>
      <th class="num">
        Supply <span class="nowrap">blocked<Info label="Supply blocked" text="Time at the supply cap, below 200 supply. {FLAG_NOTE}" /></span>
      </th>
      <th class="num">
        Chrono / <span class="nowrap">inject<Info
          label="Chrono / inject"
          text="Protoss: Chrono Boosts used out of those available. Zerg: Hatchery time under inject. Over the chosen game time. {FLAG_NOTE}"
          align="end"
        /></span>
      </th>
      <th class="num">
        Town hall / larva <span class="nowrap">idle<Info
          label="Town hall / larva idle"
          text="Protoss and Terran: Nexus or Command Center time not spent making workers, while below 70 workers (morphing and flying don't count). Zerg: Hatchery time sitting at 3 or more larvae. Over the chosen game time. {FLAG_NOTE}"
          align="end"
        /></span>
      </th>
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
        <td class="opponent" title={game.opponentNames.join(", ")}>{game.opponentNames.join(", ") || "–"}</td>
        <td class={game.result?.toLowerCase()}>{game.result ?? "–"}</td>
        <td class="tags"><TagChips tags={game.tags.filter((tag) => tag.isOwn)} /></td>
        <td class="tags"><TagChips tags={game.tags.filter((tag) => !tag.isOwn)} /></td>
        <td class="num">{gameTime(game.durationSeconds)}</td>
        {@render figure(seconds(game.supplyBlockedSeconds), flagReason(game, METRICS.supplyBlocked))}
        {@render figure(percent(game.chronoUsedPercent ?? game.injectUptimePercent), flagReason(game, macroMetric(game)))}
        {@render figure(percent(game.probeIdlePercent ?? game.larvaIdlePercent), flagReason(game, idleMetric(game)))}
      </tr>
    {:else}
      <tr><td colspan="11" class="empty">{@render empty()}</td></tr>
    {/each}
  </tbody>
</table>

<style>
  /* Long names and team games' several opponents cut off; the full list is in the tooltip. */
  .opponent {
    max-width: 120px;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  th {
    position: sticky;
    top: var(--header-height);
    background: var(--panel-solid);
    padding: 10px;
    border-bottom: 1px solid var(--border-strong);
  }
  td {
    padding: 6px 10px;
    white-space: nowrap;
  }
  /* Long tag lists cut off; each tag's full evidence is in its tooltip. */
  .tags {
    max-width: 150px;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .dim {
    color: var(--muted);
  }
  .empty {
    text-align: center;
    color: var(--muted);
    padding: var(--space-6);
  }
</style>
