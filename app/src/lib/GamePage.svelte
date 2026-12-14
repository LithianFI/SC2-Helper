<script lang="ts">
  import { onMount } from "svelte";
  import { gameDetail, listOpponents, type GameDetail, type GameRow, type OpponentRow } from "./api";
  import OpponentNotes from "./OpponentNotes.svelte";
  import ErrorNote from "./ErrorNote.svelte";
  import { describeFailure, type Failure } from "./errors";
  import SaveBuildPanel from "./SaveBuildPanel.svelte";
  import TagChips from "./TagChips.svelte";
  import { endedAt, gameTime } from "./format";
  import TimeChart from "./TimeChart.svelte";
  import Timeline from "./Timeline.svelte";
  import PlanCheck from "./PlanCheck.svelte";
  import { CHART } from "./theme";
  import { gameTiles } from "./gameTiles";
  import StatTile from "./StatTile.svelte";
  import { MIN_BENCHMARK_GAMES, benchmarkLookup } from "./trends";

  /** `row` is given for the owner's own games, which are then compared with `proRows`.
   * `backLabel` names where `onBack` goes, e.g. "Opponents". */
  let {
    gameId,
    onBack,
    backLabel,
    row = null,
    proRows = [],
    onOpenOpponent = () => {},
  }: {
    gameId: number;
    onBack: () => void;
    backLabel: string;
    row?: GameRow | null;
    proRows?: GameRow[];
    onOpenOpponent?: (toon: string) => void;
  } = $props();

  let detail = $state<GameDetail | null>(null);
  let isSavingBuild = $state(false);
  let loadError = $state<Failure | null>(null);
  /** This game's opponents as the opponent database knows them (own games only). */
  let opponents = $state<OpponentRow[]>([]);

  /** Only the owner's played games are compared with pros. */
  const comparedRow = $derived(row !== null && row.kind === "played" ? row : null);
  const proBenchmark = $derived(benchmarkLookup(proRows));
  const tiles = $derived(
    detail === null
      ? []
      : gameTiles(detail, comparedRow).map((spec) => ({
          ...spec,
          pro: spec.metric === null || comparedRow === null ? null : proBenchmark(spec.metric, comparedRow.matchup),
        })),
  );
  const hasProComparison = $derived(tiles.some((tile) => tile.pro !== null));

  function loadOpponents(toons: string[]) {
    listOpponents().then(
      (all) => (opponents = all.filter((opponent) => toons.includes(opponent.toon))),
      (error) => (loadError = describeFailure("Could not load this game's opponents.", error)),
    );
  }

  onMount(() => {
    gameDetail(gameId).then(
      (loaded) => {
        detail = loaded;
        if (row !== null) loadOpponents(loaded.opponentToons);
      },
      (error) => (loadError = describeFailure("Could not load this game.", error)),
    );
  });
</script>

<main>
  <div class="top">
    <button onclick={onBack}>← {backLabel}</button>
    {#if detail && !isSavingBuild}
      <button onclick={() => (isSavingBuild = true)}>Save as build…</button>
    {/if}
  </div>

  {#if loadError}
    <ErrorNote failure={loadError} />
  {:else if !detail}
    <p class="muted">Loading…</p>
  {:else}
    <header>
      <h2>
        {detail.map} · {detail.matchup}
        <span class={detail.result.toLowerCase()}>{detail.result}</span>
      </h2>
      <p class="muted">
        {endedAt(detail.endedAtUnix)} · {gameTime(detail.durationSeconds)} ·
        {detail.playerName} vs {detail.opponents.join(", ") || "nobody"}
        {#if !detail.isOwner}<span class="chip">observed: showing {detail.playerName}</span>{/if}
      </p>
      {#if detail.tags.length > 0}
        <p class="openings">
          {#each [{ label: detail.playerName, isOwn: true }, { label: "Opponent", isOwn: false }] as side (side.isOwn)}
            {@const tags = detail.tags.filter((tag) => tag.isOwn === side.isOwn)}
            {#if tags.length > 0}<span><span class="muted">{side.label}:</span> <TagChips {tags} showTimes /></span>{/if}
          {/each}
        </p>
      {/if}
    </header>

    <section class="panel tiles" aria-label="Game figures">
      {#each tiles as tile (tile.label)}
        <StatTile {...tile} />
      {/each}
    </section>
    {#if comparedRow !== null && !hasProComparison}
      <p class="muted">
        {proRows.length === 0
          ? "Add reference replays on the Reference tab to compare with pros."
          : `Fewer than ${MIN_BENCHMARK_GAMES} pro games in ${comparedRow.matchup} to compare with.`}
      </p>
    {/if}

    {#each opponents as opponent (opponent.toon)}
      <section class="panel opponent">
        <div class="opponent-head">
          <span>
            <strong>{opponent.name}</strong>
            <span class="muted">
              played {opponent.games} {opponent.games === 1 ? "time" : "times"} ({opponent.wins}–{opponent.losses})
            </span>
          </span>
          <button onclick={() => onOpenOpponent(opponent.toon)}>Open in Opponents</button>
        </div>
        <OpponentNotes {opponent} />
      </section>
    {/each}

    {#if isSavingBuild}
      <SaveBuildPanel {gameId} onClose={() => (isSavingBuild = false)} />
    {/if}

    <div class="layout">
      <div class="charts">
        <Timeline
          durationSeconds={detail.durationSeconds}
          lanes={[
            { label: "Supply blocked", ranges: detail.supplyBlocks, color: CHART.supplyBlock },
            ...(detail.race === "Protoss"
              ? [{ label: "Probe gaps", ranges: detail.probeGaps, color: CHART.probeGap }]
              : []),
          ]}
        />
        <PlanCheck {gameId} matchup={detail.matchup} />
        <TimeChart
          title="Workers"
          seconds={detail.series.seconds}
          lines={[{ label: "Workers", values: detail.series.workers, color: CHART.accent }]}
          bands={{ ranges: detail.probeGaps, color: CHART.probeGapBand }}
        />
        <TimeChart
          title="Supply"
          seconds={detail.series.seconds}
          lines={[
            { label: "Used", values: detail.series.supplyUsed, color: CHART.accent },
            { label: "Cap", values: detail.series.supplyCap, color: CHART.muted, isDashed: true },
          ]}
          bands={{ ranges: detail.supplyBlocks, color: CHART.supplyBlockBand }}
        />
        <TimeChart
          title="Bank (unspent)"
          seconds={detail.series.seconds}
          lines={[
            { label: "Minerals", values: detail.series.minerals, color: CHART.minerals },
            { label: "Vespene", values: detail.series.vespene, color: CHART.vespene },
          ]}
        />
      </div>

      <section class="build panel">
        <h3 class="heading">Build order</h3>
        <table>
          <tbody>
            {#each detail.build as step, index (index)}
              <tr class={step.kind}>
                <td class="time">{gameTime(step.seconds)}</td>
                <td>{step.name}</td>
              </tr>
            {:else}
              <tr><td class="muted">No build recorded</td></tr>
            {/each}
          </tbody>
        </table>
      </section>
    </div>
  {/if}
</main>

<style>
  main {
    padding: var(--space-3) var(--space-4);
  }
  .top {
    display: flex;
    justify-content: space-between;
  }
  header h2 {
    margin: var(--space-3) 0 var(--space-1);
    font-size: 18px;
    font-weight: 500;
  }
  header p {
    margin: 0 0 var(--space-2);
  }
  .opponent {
    padding: var(--space-2) var(--space-3);
    margin-bottom: var(--space-3);
  }
  .opponent-head {
    display: flex;
    justify-content: space-between;
    align-items: center;
    margin-bottom: var(--space-2);
  }
  .openings {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-1) var(--space-5);
  }
  .tiles {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-3) var(--space-5);
    padding: var(--space-3) var(--space-4);
    margin: var(--space-2) 0 var(--space-3);
  }
  .layout {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 260px;
    gap: var(--space-4);
    margin-top: var(--space-3);
    align-items: start;
  }
  .charts {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
  }
  .build {
    padding: var(--space-2) var(--space-3);
    max-height: calc(100vh - 160px);
    overflow-y: auto;
  }
  table {
    border-collapse: collapse;
    width: 100%;
  }
  td {
    padding: 2px 0;
  }
  .time {
    width: 48px;
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }
  .researched td:last-child {
    color: var(--accent);
  }
</style>
