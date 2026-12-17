<script lang="ts">
  import type { GameRow } from "./api";
  import { endedAt, gameTime } from "./format";
  import { flagReason, type BenchmarkFor } from "./flags";
  import TagChips from "./TagChips.svelte";
  import { METRICS, type TrendMetric } from "./trends";

  /** The latest played games side by side, newest first, one column each, so a figure reads across. */
  let {
    games,
    proBenchmark,
    onOpen,
  }: { games: GameRow[]; proBenchmark: BenchmarkFor; onOpen: (id: number) => void } = $props();

  /** One row per figure; race-specific pairs share a row, as each game has only one of them. */
  const ROWS: { label: string; metric: (game: GameRow) => TrendMetric }[] = [
    { label: "Supply blocked (s)", metric: () => METRICS.supplyBlocked },
    {
      label: "Chrono / inject (%)",
      metric: (game) => (game.chronoUsedPercent !== null ? METRICS.chronoUsed : METRICS.injectUptime),
    },
    {
      label: "Town hall / larva idle (%)",
      metric: (game) => (game.larvaIdlePercent !== null ? METRICS.larvaIdle : METRICS.nexusIdle),
    },
    { label: "Workers at 6:00", metric: () => METRICS.workersAt6 },
    { label: "Worker targets hit (%)", metric: () => METRICS.workerTargets },
    { label: "Income at 8:00", metric: () => METRICS.incomeAt8 },
    { label: "Spending quotient", metric: () => METRICS.spendingQuotient },
    { label: "Average unspent", metric: () => METRICS.averageUnspent },
    { label: "2nd base", metric: () => METRICS.secondBase },
    { label: "3rd base", metric: () => METRICS.thirdBase },
  ];

  const tagsOf = (game: GameRow, isOwn: boolean) => game.tags.filter((tag) => tag.isOwn === isOwn);
</script>

<div class="panel">
  <table class="data-table">
    <thead>
      <tr>
        <th></th>
        {#each games as game (game.id)}
          <th>
            <button class="link game" onclick={() => onOpen(game.id)} title="Open game">
              {game.map}
            </button>
            <span class="muted when">{endedAt(game.endedAtUnix)}</span>
          </th>
        {/each}
      </tr>
    </thead>
    <tbody>
      <tr>
        <td class="label">Result</td>
        {#each games as game (game.id)}
          <td class={game.result?.toLowerCase()}>
            {game.result ?? "–"} <span class="muted">· {game.matchup ?? "–"} · {gameTime(game.durationSeconds)}</span>
          </td>
        {/each}
      </tr>
      <tr>
        <td class="label">Opponent</td>
        {#each games as game (game.id)}
          <td class="clip" title={game.opponentNames.join(", ")}>{game.opponentNames.join(", ") || "–"}</td>
        {/each}
      </tr>
      <tr>
        <td class="label">Your opening</td>
        {#each games as game (game.id)}
          <td class="tags"><TagChips tags={tagsOf(game, true)} /></td>
        {/each}
      </tr>
      <tr>
        <td class="label">Their opening</td>
        {#each games as game (game.id)}
          <td class="tags"><TagChips tags={tagsOf(game, false)} /></td>
        {/each}
      </tr>
      {#each ROWS as row (row.label)}
        <tr>
          <td class="label">{row.label}</td>
          {#each games as game (game.id)}
            {@const metric = row.metric(game)}
            {@const value = metric.value(game)}
            {@const reason = flagReason(game, metric, proBenchmark)}
            <td class="num" class:warn={reason !== null} title={reason}>
              {value === null ? "–" : metric.format(value)}{#if reason}<span
                  class="flag"
                  role="img"
                  aria-label={reason}>⚠&#xFE0E;</span
                >{/if}
            </td>
          {/each}
        </tr>
      {/each}
    </tbody>
  </table>
</div>

<style>
  table {
    table-layout: fixed;
  }
  th {
    padding: 10px;
    /* Map names and dates read as written, not as the table's uppercase labels. */
    text-transform: none;
    letter-spacing: normal;
    text-align: left;
    vertical-align: bottom;
    border-bottom: 1px solid var(--border-strong);
  }
  th:first-child {
    width: 170px;
  }
  td {
    padding: 6px 10px;
    white-space: nowrap;
  }
  td.num {
    text-align: left;
  }
  .label {
    color: var(--muted);
  }
  .game {
    display: block;
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-weight: 600;
    text-align: left;
  }
  .when {
    display: block;
    font-size: 12px;
    font-weight: normal;
  }
  /* Columns are narrow, so openings wrap instead of cutting off. */
  .tags {
    white-space: normal;
    line-height: 1.8;
  }
  .clip {
    overflow: hidden;
    text-overflow: ellipsis;
  }
</style>
