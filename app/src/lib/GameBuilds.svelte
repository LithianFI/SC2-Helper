<script lang="ts">
  import type { GameDetail, GameRef, StepCheck } from "./api";
  import BuildTable from "./BuildTable.svelte";
  import PlanPicker from "./PlanPicker.svelte";

  /** The shown player's build, checked against a planned build, beside an opponent's. Both mark
   * the game page's moment (`cursorSeconds`). */
  let { game, detail, cursorSeconds }: { game: GameRef; detail: GameDetail; cursorSeconds: number } = $props();

  let checks = $state<StepCheck[] | null>(null);
  /** Whose build shows beside the shown player's, in team games; by default the first opponent's. */
  let opponentBuildId = $state<number | null>(null);
  const opponentBuild = $derived(
    detail.opponentBuilds.find((entry) => entry.playerId === opponentBuildId) ?? detail.opponentBuilds[0] ?? null,
  );
</script>

<div class="builds">
  <section class="build own panel" aria-label="Build order of {detail.playerName}">
    <div class="head">
      <h3 class="heading" title={detail.playerName}>{detail.playerName}</h3>
      {#key detail.playerId}
        <PlanPicker {game} playerId={detail.playerId} matchup={detail.matchup} onChecks={(found) => (checks = found)} />
      {/key}
    </div>
    <BuildTable steps={detail.build} {checks} {cursorSeconds} />
  </section>
  {#if opponentBuild !== null}
    <section class="build panel" aria-label="Build order of {opponentBuild.name}">
      <div class="head">
        {#if detail.opponentBuilds.length > 1}
          <select
            aria-label="Opponent whose build is shown"
            value={opponentBuild.playerId}
            onchange={(event) => (opponentBuildId = Number(event.currentTarget.value))}
          >
            {#each detail.opponentBuilds as entry (entry.playerId)}
              <option value={entry.playerId}>{entry.name} ({entry.race})</option>
            {/each}
          </select>
        {:else}
          <h3 class="heading" title={opponentBuild.name}>{opponentBuild.name}</h3>
        {/if}
      </div>
      <BuildTable steps={opponentBuild.build} {cursorSeconds} />
    </section>
  {/if}
</div>

<style>
  /* Capped widths keep each step close to its times; the plan's columns make the own build wider. */
  .builds {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-3);
    align-items: flex-start;
  }
  .build {
    flex: 0 1 460px;
    min-width: 340px;
    padding: 0 var(--space-3) var(--space-2);
  }
  .build.own {
    flex-basis: 620px;
  }
  /* The name and plan stay in view while the build scrolls past. */
  .head {
    position: sticky;
    top: calc(var(--header-height) + var(--tabs-height, 0px));
    z-index: 1;
    display: flex;
    align-items: center;
    gap: var(--space-4);
    min-height: 40px;
    background: var(--panel-solid);
  }
  .head .heading {
    margin: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
