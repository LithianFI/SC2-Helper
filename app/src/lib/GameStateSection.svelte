<script lang="ts">
  import type { MapView, PlayerState } from "./api";
  import { gameTime } from "./format";
  import { stateAt, type StateCount } from "./gameState";
  import Minimap from "./Minimap.svelte";
  import Info from "./Info.svelte";
  import type { TimeCursor } from "./timeCursor";

  /** Every player's units, structures and upgrades at the page's moment (`cursor`, shared with
   * the charts), which the slider moves. */
  let {
    players,
    minimap,
    durationSeconds,
    cursor,
  }: { players: PlayerState[]; minimap: MapView; durationSeconds: number; cursor: TimeCursor } = $props();

  const STEP_SECONDS = 10;

  const shown = $derived(players.map((player) => ({ player, state: stateAt(player, cursor.seconds) })));

  function move(by: number) {
    cursor.seconds = Math.min(Math.max(cursor.seconds + by, 0), Math.floor(durationSeconds));
  }

  const KEY_STEPS: Record<string, number> = { ArrowLeft: -1, ArrowRight: 1 };

  /** Left/Right move the moment by a second (Shift: ten) anywhere on the page, unless typing or
   * on a control that uses the arrows itself (the slider does this already). */
  function onKeydown(event: KeyboardEvent) {
    const direction = KEY_STEPS[event.key];
    if (direction === undefined || event.defaultPrevented || event.ctrlKey || event.altKey || event.metaKey) return;
    if (usesArrowKeys(event.target)) return;
    event.preventDefault();
    move(direction * (event.shiftKey ? STEP_SECONDS : 1));
  }

  function usesArrowKeys(target: EventTarget | null): boolean {
    if (!(target instanceof HTMLElement)) return false;
    return target.isContentEditable || ["INPUT", "SELECT", "TEXTAREA"].includes(target.tagName);
  }

  const countText = (count: StateCount) => (count.finished > 0 || count.inProgress === 0 ? String(count.finished) : "");
</script>

<svelte:window onkeydown={onKeydown} />

<section class="panel" aria-label="Game state">
  <h3 class="heading">
    <span class="nowrap">Game state<Info
        label="Game state"
        text="What each player had at this moment, from the replay. +N: being made (units in production, structures building, research under way). The bank comes from the replay's snapshots, ~7 s apart. The minimap shows structures where they stood and units near where the replay last saw them: where they appeared, in fights (it samples units that deal or take damage, ~every 11 s) and where they died. Armies aren't recorded between fights. Click the timeline or a chart to jump there; ← → step a second (Shift: ten)."
      /></span>
  </h3>
  <div class="scrubber">
    <button onclick={() => move(-STEP_SECONDS)} aria-label="Back {STEP_SECONDS} seconds">−{STEP_SECONDS}s</button>
    <input
      type="range"
      min="0"
      max={Math.floor(durationSeconds)}
      step="1"
      bind:value={cursor.seconds}
      aria-label="Game time"
      aria-valuetext={gameTime(cursor.seconds)}
    />
    <button onclick={() => move(STEP_SECONDS)} aria-label="Forward {STEP_SECONDS} seconds">+{STEP_SECONDS}s</button>
    <span class="clock">{gameTime(cursor.seconds)}</span>
  </div>
  <div class="body">
    <Minimap view={minimap} seconds={cursor.seconds} {players} />
    <div class="players">
      {#each shown as { player, state } (player.playerId)}
        <div class="player">
          <h4 title={player.name}>{player.name} <span class="muted">{player.race}</span></h4>
          <dl class="figures">
            <div><dt>Supply</dt><dd>{state.supply} / {state.cap}</dd></div>
            <div>
              <dt>Workers</dt>
              <dd>{state.workers.finished}{#if state.workers.inProgress > 0}<span class="making"> +{state.workers.inProgress}</span>{/if}</dd>
            </div>
            <div>
              <dt>Bank</dt>
              <dd>
                {#if state.minerals === null}–{:else}<span class="minerals">{state.minerals}</span> / <span class="vespene"
                    >{state.vespene}</span
                  >{/if}
              </dd>
            </div>
          </dl>
          {@render group("Units", state.units)}
          {@render group("Structures", state.structures)}
          {@render group("Upgrades", state.upgrades, true)}
        </div>
      {/each}
    </div>
  </div>
</section>

{#snippet group(title: string, counts: StateCount[], isUpgrades = false)}
  <div class="group">
    <span class="group-title">{title}</span>
    {#if counts.length === 0}
      <span class="muted">none</span>
    {:else}
      <ul>
        {#each counts as count (count.name)}
          <li class:researching={isUpgrades && count.inProgress > 0}>
            {#if isUpgrades}
              {count.name}{#if count.inProgress > 0}<span class="making"> (researching)</span>{/if}
            {:else}
              <span class="count">{countText(count)}</span>{count.name}{#if count.inProgress > 0}<span class="making">
                  +{count.inProgress}</span
                >{/if}
            {/if}
          </li>
        {/each}
      </ul>
    {/if}
  </div>
{/snippet}

<style>
  section {
    padding: var(--space-2) var(--space-3);
  }
  .scrubber {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    margin-bottom: var(--space-3);
  }
  .scrubber input {
    flex: 1;
  }
  .clock {
    width: 3.5em;
    text-align: right;
    font-variant-numeric: tabular-nums;
  }
  .body {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-start;
    gap: var(--space-4);
  }
  .players {
    flex: 1;
    min-width: 240px;
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(240px, 1fr));
    gap: var(--space-4);
  }
  h4 {
    margin: 0 0 var(--space-2);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .figures {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-1) var(--space-4);
    margin: 0 0 var(--space-2);
  }
  .figures div {
    display: flex;
    gap: var(--space-1);
  }
  dt {
    color: var(--muted);
  }
  dd {
    margin: 0;
    font-variant-numeric: tabular-nums;
  }
  .minerals {
    color: var(--minerals);
  }
  .vespene {
    color: var(--vespene);
  }
  .group {
    margin-bottom: var(--space-2);
  }
  .group-title {
    display: block;
    color: var(--muted);
    font-size: 12px;
    margin-bottom: 2px;
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
    columns: 2;
    column-gap: var(--space-4);
  }
  li {
    break-inside: avoid;
    font-variant-numeric: tabular-nums;
  }
  .count {
    display: inline-block;
    min-width: 2em;
  }
  .making {
    color: var(--muted);
  }
  .researching {
    color: var(--muted);
  }
</style>
