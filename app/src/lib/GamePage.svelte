<script lang="ts">
  import { onMount } from "svelte";
  import { gameDetail, listOpponents, type GameDetail, type GameRow, type OpponentRow, type TimeRange } from "./api";
  import OpponentNotes from "./OpponentNotes.svelte";
  import ProComparison from "./ProComparison.svelte";
  import SaveBuildPanel from "./SaveBuildPanel.svelte";
  import TagChips from "./TagChips.svelte";
  import { endedAt, gameTime, unitName } from "./format";
  import TimeChart from "./TimeChart.svelte";
  import Timeline from "./Timeline.svelte";
  import PlanCheck from "./PlanCheck.svelte";
  import { CHART } from "./theme";

  /** `row` is given for the owner's own games, which are then compared with `proRows`. */
  let {
    gameId,
    onBack,
    row = null,
    proRows = [],
    onOpenOpponent = () => {},
  }: {
    gameId: number;
    onBack: () => void;
    row?: GameRow | null;
    proRows?: GameRow[];
    onOpenOpponent?: (toon: string) => void;
  } = $props();


  let detail = $state<GameDetail | null>(null);
  let isSavingBuild = $state(false);
  let loadError = $state<string | null>(null);
  /** This game's opponents as the opponent database knows them (own games only). */
  let opponents = $state<OpponentRow[]>([]);

  const totalSeconds = (ranges: TimeRange[]) =>
    Math.round(ranges.reduce((sum, range) => sum + range.endSeconds - range.startSeconds, 0));

  function loadOpponents(toons: string[]) {
    listOpponents().then(
      (all) => (opponents = all.filter((opponent) => toons.includes(opponent.toon))),
      (error) => (loadError = String(error)),
    );
  }

  onMount(() => {
    gameDetail(gameId).then(
      (loaded) => {
        detail = loaded;
        if (row !== null) loadOpponents(loaded.opponentToons);
      },
      (error) => (loadError = String(error)),
    );
  });
</script>

<main>
  <div class="top">
    <button onclick={onBack}>← Games</button>
    {#if detail && !isSavingBuild}
      <button onclick={() => (isSavingBuild = true)}>Save as build…</button>
    {/if}
  </div>

  {#if loadError}
    <p class="error">Could not load the game: {loadError}</p>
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
        {#if !detail.isOwner}<span class="tag">observed: showing {detail.playerName}</span>{/if}
      </p>
      {#if detail.tags.length > 0}
        <p class="openings">
          {#each [{ label: detail.playerName, isOwn: true }, { label: "Opponent", isOwn: false }] as side (side.isOwn)}
            {@const tags = detail.tags.filter((tag) => tag.isOwn === side.isOwn)}
            {#if tags.length > 0}<span><span class="muted">{side.label}:</span> <TagChips {tags} showTimes /></span>{/if}
          {/each}
        </p>
      {/if}
      <p class="facts">
        <span>Supply blocked {totalSeconds(detail.supplyBlocks)}s ({detail.supplyBlocks.length}×)</span>
        {#if detail.race === "Protoss"}<span title="Summed over Nexuses, while below 70 workers">Nexus idle {totalSeconds(detail.probeGaps)}s</span>{/if}
        {#if detail.chrono}
          <span>
            Chrono {detail.chrono.casts} of {Math.floor(detail.chrono.castsAvailable)} available,
            {Math.floor(detail.chrono.castsWasted)} wasted at full energy
          </span>
        {/if}
        {#if detail.inject && detail.inject.uptimePercent !== null}
          <span title="Share of Hatchery time under inject, from the first Queen until {detail.inject.windowMinutes}:00">
            Inject uptime {Math.round(detail.inject.uptimePercent)}% ({detail.inject.injects} injects)
          </span>
        {/if}
        <span>{detail.workersBuilt} workers built</span>
        {#if detail.spendingQuotient !== null}
          <span title="Spending quotient: spending relative to income; higher is better">
            SQ {Math.round(detail.spendingQuotient)}
          </span>
        {/if}
        {#if detail.averageUnspent !== null}
          <span>Avg. unspent {Math.round(detail.averageUnspent)}</span>
        {/if}
        {#if detail.secondBaseSeconds !== null}
          <span>
            2nd base {gameTime(detail.secondBaseSeconds)}{#if detail.thirdBaseSeconds !== null}, 3rd
              {gameTime(detail.thirdBaseSeconds)}{/if}
          </span>
        {/if}
      </p>
    </header>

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
        {#if row !== null && row.kind === "played"}
          <ProComparison {row} {proRows} />
        {/if}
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
                <td>{unitName(step.name)}</td>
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
    padding: 12px 16px;
  }
  .top {
    display: flex;
    justify-content: space-between;
  }
  header h2 {
    margin: 12px 0 4px;
    font-size: 18px;
    font-weight: 500;
  }
  header p {
    margin: 0 0 6px;
  }
  .opponent {
    padding: 8px 12px;
    margin-bottom: 12px;
  }
  .opponent-head {
    display: flex;
    justify-content: space-between;
    align-items: center;
    margin-bottom: 6px;
  }
  .openings {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 24px;
  }
  .facts {
    display: flex;
    flex-wrap: wrap;
    gap: 6px 20px;
  }
  .layout {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 260px;
    gap: 16px;
    margin-top: 12px;
    align-items: start;
  }
  .charts {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .build {
    padding: 8px 12px;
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
  .muted {
    color: var(--muted);
  }
  .win {
    color: var(--win);
  }
  .loss {
    color: var(--loss);
  }
  .error {
    color: var(--loss);
  }
  .tag {
    font-size: 12px;
    border: 1px solid var(--border);
    border-radius: 3px;
    padding: 0 4px;
    margin-left: 6px;
  }
</style>
