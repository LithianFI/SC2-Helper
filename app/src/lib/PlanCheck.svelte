<script lang="ts">
  import { onMount } from "svelte";
  import { compareBuild, listBuilds, type Build, type StepCheck } from "./api";
  import { gameTime } from "./format";

  let { gameId, matchup }: { gameId: number; matchup: string } = $props();

  /** Within this many seconds of the plan counts as on time. */
  const ON_TIME_SECONDS = 5;
  /** Later than this is clearly late. */
  const VERY_LATE_SECONDS = 20;

  let builds = $state<Build[]>([]);
  let buildId = $state<string | null>(null);
  let checks = $state<StepCheck[]>([]);
  let loadError = $state<string | null>(null);

  async function compare(id: string) {
    buildId = id;
    try {
      checks = await compareBuild(gameId, id);
      loadError = null;
    } catch (error) {
      loadError = String(error);
    }
  }

  onMount(async () => {
    try {
      const view = await listBuilds();
      builds = view.builds.filter((build) => build.matchup === matchup);
      const preferred = builds.find((build) => build.id === view.selected[matchup]) ?? builds[0];
      if (preferred) await compare(preferred.id);
    } catch (error) {
      loadError = String(error);
    }
  });

  function delta(check: StepCheck): { text: string; tone: string } {
    if (!check.isChecked) return { text: "not checked", tone: "muted" };
    if (check.actualSeconds === null) return { text: "missed", tone: "bad" };
    const seconds = Math.round(check.actualSeconds - check.plannedSeconds);
    const text = seconds === 0 ? "on time" : `${seconds > 0 ? "+" : "−"}${Math.abs(seconds)}s`;
    if (seconds > VERY_LATE_SECONDS) return { text, tone: "bad" };
    if (seconds > ON_TIME_SECONDS) return { text, tone: "late" };
    if (seconds < -ON_TIME_SECONDS) return { text, tone: "early" };
    return { text, tone: "ok" };
  }
</script>

{#if builds.length > 0 || loadError}
  <section class="panel">
    <div class="header">
      <h3 class="heading">Planned vs actual</h3>
      {#if builds.length > 1}
        <select value={buildId} onchange={(event) => compare(event.currentTarget.value)}>
          {#each builds as build (build.id)}<option value={build.id}>{build.name}</option>{/each}
        </select>
      {:else if builds.length === 1}
        <span class="muted">{builds[0].name}</span>
      {/if}
    </div>
    {#if loadError}<p class="error">{loadError}</p>{/if}
    <table>
      <thead>
        <tr><th class="num">Plan</th><th>Step</th><th class="num">Actual</th><th class="num">Difference</th></tr>
      </thead>
      <tbody>
        {#each checks as check, index (index)}
          {@const result = delta(check)}
          <tr>
            <td class="num muted">{gameTime(check.plannedSeconds)}</td>
            <td>
              {check.text}
              {#if check.isChecked && check.found > 0 && check.found < check.count}
                <span class="bad">({check.found} of {check.count})</span>
              {/if}
            </td>
            <td class="num" title={check.isEstimated ? "Estimated from when it finished" : ""}>
              {check.actualSeconds === null ? "–" : `${check.isEstimated ? "≈" : ""}${gameTime(check.actualSeconds)}`}
            </td>
            <td class="num {result.tone}">{result.text}</td>
          </tr>
        {/each}
      </tbody>
    </table>
  </section>
{/if}

<style>
  section {
    padding: 8px 12px;
  }
  .header {
    display: flex;
    align-items: center;
    gap: 12px;
    margin-bottom: 4px;
  }
  .header .heading {
    margin: 0;
  }
  table {
    width: 100%;
    border-collapse: collapse;
  }
  th {
    font-size: 11px;
    font-weight: 600;
    letter-spacing: 0.1em;
    text-transform: uppercase;
    color: var(--muted);
    text-align: left;
    padding: 4px 8px;
    border-bottom: 1px solid var(--border);
  }
  td {
    padding: 3px 8px;
    border-bottom: 1px solid rgba(29, 54, 88, 0.5);
  }
  .num {
    text-align: right;
    font-variant-numeric: tabular-nums;
    width: 80px;
  }
  .muted {
    color: var(--muted);
  }
  .ok {
    color: var(--text);
  }
  .early {
    color: var(--win);
  }
  .late {
    color: var(--warn);
  }
  .bad {
    color: var(--loss);
  }
  .error {
    color: var(--loss);
  }
</style>
