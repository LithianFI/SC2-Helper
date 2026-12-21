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
  import { versusRandom } from "./matchups";
  import ErrorNote from "./ErrorNote.svelte";
  import { describeFailure, type Failure } from "./errors";

  /** Picks the planned build `playerId`'s build (the player the game page shows) is checked
   * against, and hands the checks to `onChecks`: null when "None" is picked. */
  let {
    game,
    playerId,
    matchup,
    onChecks,
  }: { game: GameRef; playerId: number; matchup: string; onChecks: (checks: StepCheck[] | null) => void } = $props();

  /** Only stored games keep a picked build; an opened file has no record to keep it in. */
  const gameId = $derived(storedId(game));
  const NOTHING_PLANNED: PlannedBuild = { buildId: null, source: "none" };
  /** The "None" option's value: no build ids are empty. */
  const NO_PLAN = "";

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
  let loadError = $state<Failure | null>(null);

  async function compare(id: string | null) {
    buildId = id;
    if (id === null) {
      onChecks(null);
      loadError = null;
      return;
    }
    try {
      onChecks(await compareBuild(game, id, playerId));
      loadError = null;
    } catch (error) {
      loadError = describeFailure("Could not check this game against the build.", error);
    }
  }

  /** Saves the choice for this game, then checks against it. */
  async function pick(id: string | null) {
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
      if (planned.source === "picked" && planned.buildId === null) {
        source = "picked";
        await compare(null);
        return;
      }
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
</script>

{#if builds.length > 0}
  <label class="picker">
    <span class="muted">Plan</span>
    <select
      value={buildId ?? NO_PLAN}
      onchange={(event) => pick(event.currentTarget.value === NO_PLAN ? null : event.currentTarget.value)}
      aria-label="Planned build"
    >
      <option value={NO_PLAN}>None</option>
      {#each builds as build (build.id)}<option value={build.id}
          >{build.name}{build.matchup === matchup ? "" : ` (${build.matchup})`}</option
        >{/each}
    </select>
    <span class="muted note">
      {missingBuildId ? `${missingBuildId} no longer exists: current build` : SOURCE_NOTES[source]}
    </span>
  </label>
{/if}
{#if loadError}<ErrorNote failure={loadError} />{/if}

<style>
  .picker {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    min-width: 0;
  }
  .picker select {
    min-width: 0;
  }
  .note {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
</style>
