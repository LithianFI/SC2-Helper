<script lang="ts">
  import { onMount } from "svelte";
  import {
    compareBuild,
    listBuilds,
    pickGameBuild,
    plannedBuild,
    storedId,
    type Build,
    type GameRef,
    type PlannedBuild,
    type StepCheck,
  } from "./api";
  import { gameTime } from "./format";
  import { versusRandom } from "./matchups";
  import ErrorNote from "./ErrorNote.svelte";
  import { describeFailure, type Failure } from "./errors";

  /** `playerId`: whose build is checked, the player the game page shows. */
  let { game, playerId, matchup }: { game: GameRef; playerId: number; matchup: string } = $props();

  /** Only stored games keep a picked build; an opened file has no record to keep it in. */
  const gameId = $derived(storedId(game));
  const NOTHING_PLANNED: PlannedBuild = { buildId: null, source: "none" };

  /** Within this many seconds of the plan counts as on time. */
  const ON_TIME_SECONDS = 5;
  /** Later than this is clearly late. */
  const VERY_LATE_SECONDS = 20;

  /** Where the shown build comes from: picked for this game, ran live, or the matchup's current one. */
  type Source = "picked" | "live" | "current";
  const SOURCE_NOTES: Record<Source, string> = {
    picked: "picked for this game",
    live: "ran in live mode",
    current: "no live record: current build",
  };

  let builds = $state<Build[]>([]);
  let buildId = $state<string | null>(null);
  let source = $state<Source>("current");
  /** The build recorded for this game, when its file is gone. */
  let missingBuildId = $state<string | null>(null);
  let checks = $state<StepCheck[]>([]);
  let loadError = $state<Failure | null>(null);

  async function compare(id: string) {
    buildId = id;
    try {
      checks = await compareBuild(game, id, playerId);
      loadError = null;
    } catch (error) {
      loadError = describeFailure("Could not check this game against the build.", error);
    }
  }

  /** Saves the choice for this game, then checks against it. */
  async function pick(id: string) {
    if (gameId === null) {
      await compare(id);
      return;
    }
    try {
      await pickGameBuild(gameId, id);
      source = "picked";
      missingBuildId = null;
    } catch (error) {
      loadError = describeFailure("Could not save the build for this game.", error);
      return;
    }
    await compare(id);
  }

  onMount(async () => {
    try {
      const [view, planned] = await Promise.all([listBuilds(), gameId === null ? NOTHING_PLANNED : plannedBuild(gameId, matchup)]);
      // Builds for a Random opponent fit any opponent race; the replay shows the race they rolled.
      builds = [
        ...view.builds.filter((build) => build.matchup === matchup),
        ...view.builds.filter((build) => build.matchup !== matchup && build.matchup === versusRandom(matchup)),
      ];
      const recorded = builds.find((build) => build.id === planned.buildId);
      if (planned.source !== "none" && recorded) {
        source = planned.source;
        await compare(recorded.id);
        return;
      }
      missingBuildId = planned.buildId;
      const current = builds.find((build) => build.id === view.selected[matchup]) ?? builds[0];
      if (current) await compare(current.id);
    } catch (error) {
      loadError = describeFailure("Could not read the build files.", error);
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
      {#if builds.length > 0}
        <select value={buildId} onchange={(event) => pick(event.currentTarget.value)} aria-label="Planned build">
          {#each builds as build (build.id)}<option value={build.id}
              >{build.name}{build.matchup === matchup ? "" : ` (${build.matchup})`}</option
            >{/each}
        </select>
        <span class="muted">
          {missingBuildId ? `${missingBuildId} no longer exists: current build` : SOURCE_NOTES[source]}
        </span>
      {/if}
    </div>
    {#if loadError}<ErrorNote failure={loadError} />{/if}
    <table class="data-table">
      <thead>
        <tr><th class="num">Plan</th><th>Step</th><th class="num">Actual</th><th class="num">Difference</th></tr>
      </thead>
      <tbody>
        {#each checks as check, index (index)}
          {@const result = delta(check)}
          <tr>
            <td class="num muted">{@render supply(check.plannedSupply, "Planned supply")}{gameTime(check.plannedSeconds)}</td>
            <td>
              {check.text}
              {#if check.isChecked && check.found > 0 && check.found < check.count}
                <span class="bad">({check.found} of {check.count})</span>
              {/if}
            </td>
            <td class="num" title={check.isEstimated ? "Estimated from when it finished" : ""}>
              {@render supply(check.actualSupply, "Supply when it started")}
              {check.actualSeconds === null ? "–" : `${check.isEstimated ? "≈" : ""}${gameTime(check.actualSeconds)}`}
            </td>
            <td class="num {result.tone}">{result.text}</td>
          </tr>
        {/each}
      </tbody>
    </table>
  </section>
{/if}

{#snippet supply(value: number | null, label: string)}
  {#if value !== null}<span class="supply" title={label}>{value}</span>{/if}
{/snippet}

<style>
  section {
    padding: var(--space-2) var(--space-3);
  }
  .header {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    margin-bottom: var(--space-1);
  }
  .header .heading {
    margin: 0;
  }
  th {
    padding: 4px 8px;
    border-bottom: 1px solid var(--border);
  }
  td {
    padding: 3px 8px;
  }
  .num {
    width: 80px;
  }
  .supply {
    color: var(--muted);
    margin-right: var(--space-1);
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
</style>
