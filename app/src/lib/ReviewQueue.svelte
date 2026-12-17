<script lang="ts" module>
  /** Losses among this many latest games are considered. */
  export const REVIEW_WINDOW = 30;
</script>

<script lang="ts">
  import type { GameRow } from "./api";
  import { endedAt } from "./format";
  import { flagOf, type BenchmarkFor } from "./flags";
  import { TREND_METRICS } from "./trends";

  /** `games`: played games, newest first. Lists the recent losses furthest off the benchmarks, worst
   * first, as the replays most worth watching again. */
  let {
    games,
    proBenchmark,
    onOpen,
  }: { games: GameRow[]; proBenchmark: BenchmarkFor; onOpen: (id: number) => void } = $props();

  /** A short list to act on, not every loss with a flag. */
  const SHOWN_GAMES = 5;
  /** APM sits below pros' in nearly every game, so it would rank games by nothing in particular. */
  const REVIEWED_METRICS = TREND_METRICS.filter((metric) => metric.key !== "apm");

  const queue = $derived(
    games
      .slice(0, REVIEW_WINDOW)
      .filter((game) => game.result === "Loss")
      .map((game) => {
        const found = flags(game);
        return { game, reasons: found, score: found.reduce((sum, item) => sum + item.severity, 0) };
      })
      .filter((entry) => entry.reasons.length > 0)
      .sort((first, second) => second.score - first.score)
      .slice(0, SHOWN_GAMES),
  );

  /** The game's flagged figures, worst first. */
  function flags(game: GameRow) {
    return REVIEWED_METRICS.flatMap((metric) => {
      const value = metric.value(game);
      const flag = flagOf(game, metric, proBenchmark);
      return value === null || flag === null ? [] : [{ label: metric.label, value: metric.format(value), ...flag }];
    }).sort((first, second) => second.severity - first.severity);
  }

  function openOnEnter(event: KeyboardEvent, id: number) {
    if (event.key === "Enter") onOpen(id);
  }
</script>

<div class="panel">
  <table class="data-table">
    <tbody>
      {#each queue as { game, reasons: found } (game.id)}
        <tr class="clickable" tabindex="0" onclick={() => onOpen(game.id)} onkeydown={(event) => openOnEnter(event, game.id)}>
          <td class="when">{endedAt(game.endedAtUnix)}</td>
          <td>{game.map}</td>
          <td>{game.matchup ?? "–"} <span class="muted">{game.opponentNames.join(", ")}</span></td>
          <td>
            <!-- A flex row inside the cell: the cell itself must stay a table cell. -->
            <div class="reasons">
              {#each found as item (item.label)}
                <span class="chip warn" title={item.reason}>{item.label}: {item.value}</span>
              {/each}
            </div>
          </td>
        </tr>
      {:else}
        <tr>
          <td class="empty">No losses among your last {REVIEW_WINDOW} games with a figure far off the benchmarks.</td>
        </tr>
      {/each}
    </tbody>
  </table>
</div>

<style>
  td {
    padding: 6px 10px;
    vertical-align: top;
  }
  .when {
    white-space: nowrap;
  }
  .reasons {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-1);
  }
  .empty {
    text-align: center;
    color: var(--muted);
    padding: var(--space-5);
  }
</style>
