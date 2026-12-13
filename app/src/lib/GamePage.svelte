<script lang="ts">
  import { onMount } from "svelte";
  import { gameDetail, type GameDetail, type TimeRange } from "./api";
  import { endedAt, gameTime, unitName } from "./format";
  import TimeChart from "./TimeChart.svelte";
  import Timeline from "./Timeline.svelte";

  let { gameId, onBack }: { gameId: number; onBack: () => void } = $props();

  // Chart colors; the theme variables can't be read by the canvas directly.
  const ACCENT = "#40c4d2";
  const MUTED = "#8592a6";
  const MINERALS = "#6fa8ff";
  const VESPENE = "#5fcf80";
  const SUPPLY_BLOCK = "#e06c6c";
  const PROBE_GAP = "#e0b050";
  const SUPPLY_BLOCK_BAND = "rgba(224, 108, 108, 0.18)";
  const PROBE_GAP_BAND = "rgba(224, 176, 80, 0.15)";

  let detail = $state<GameDetail | null>(null);
  let loadError = $state<string | null>(null);

  const totalSeconds = (ranges: TimeRange[]) =>
    Math.round(ranges.reduce((sum, range) => sum + range.endSeconds - range.startSeconds, 0));

  onMount(() => {
    gameDetail(gameId).then(
      (loaded) => (detail = loaded),
      (error) => (loadError = String(error)),
    );
  });
</script>

<main>
  <button onclick={onBack}>← Games</button>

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
      <p class="facts">
        <span>Supply blocked {totalSeconds(detail.supplyBlocks)}s ({detail.supplyBlocks.length}×)</span>
        {#if detail.race === "Protoss"}<span title="Summed over Nexuses, while below 70 workers">Nexus idle {totalSeconds(detail.probeGaps)}s</span>{/if}
        {#if detail.chrono}
          <span>
            Chrono {detail.chrono.casts} of {Math.floor(detail.chrono.castsAvailable)} available,
            {Math.floor(detail.chrono.castsWasted)} wasted at full energy
          </span>
        {/if}
        <span>{detail.workersBuilt} workers built</span>
      </p>
    </header>

    <div class="layout">
      <div class="charts">
        <Timeline
          durationSeconds={detail.durationSeconds}
          lanes={[
            { label: "Supply blocked", ranges: detail.supplyBlocks, color: SUPPLY_BLOCK },
            ...(detail.race === "Protoss"
              ? [{ label: "Probe gaps", ranges: detail.probeGaps, color: PROBE_GAP }]
              : []),
          ]}
        />
        <TimeChart
          title="Workers"
          seconds={detail.series.seconds}
          lines={[{ label: "Workers", values: detail.series.workers, color: ACCENT }]}
          bands={{ ranges: detail.probeGaps, color: PROBE_GAP_BAND }}
        />
        <TimeChart
          title="Supply"
          seconds={detail.series.seconds}
          lines={[
            { label: "Used", values: detail.series.supplyUsed, color: ACCENT },
            { label: "Cap", values: detail.series.supplyCap, color: MUTED, isDashed: true },
          ]}
          bands={{ ranges: detail.supplyBlocks, color: SUPPLY_BLOCK_BAND }}
        />
        <TimeChart
          title="Bank (unspent)"
          seconds={detail.series.seconds}
          lines={[
            { label: "Minerals", values: detail.series.minerals, color: MINERALS },
            { label: "Vespene", values: detail.series.vespene, color: VESPENE },
          ]}
        />
      </div>

      <section class="build">
        <h3>Build order</h3>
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
  header h2 {
    margin: 12px 0 4px;
    font-size: 18px;
    font-weight: 500;
  }
  header p {
    margin: 0 0 6px;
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
    background: var(--panel);
    border: 1px solid var(--border);
    border-radius: 6px;
    padding: 8px 12px;
    max-height: calc(100vh - 160px);
    overflow-y: auto;
  }
  .build h3 {
    margin: 0 0 6px;
    font-size: 13px;
    font-weight: 500;
    color: var(--muted);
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
