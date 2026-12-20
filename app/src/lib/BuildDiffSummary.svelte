<script lang="ts">
  import type { BuildDiff, PaceSide } from "./api";
  import { gameTime, percent } from "./format";

  /** Where two builds split and where one fell behind, with each side's macro meanwhile. */
  let {
    diff,
    colors,
    races,
  }: {
    diff: BuildDiff;
    /** Side A's and B's. */
    colors: string[];
    races: string[];
  } = $props();

  const SIDE_NAMES = ["A", "B"] as const;
  /** Less than this apart reads as the same; the behind side is marked only past it. */
  const SUPPLY_BLOCK_MARGIN_SECONDS = 5;
  const IDLE_MARGIN = 0.1;
  const BANK_MARGIN = 150;
  const WORKER_MARGIN = 2;

  interface Fact {
    label: string;
    format: (side: PaceSide) => string;
    /** How much worse the first is than the second; null when either is missing. */
    worseBy: (side: PaceSide, other: PaceSide) => number | null;
    margin: number;
  }

  const behind = $derived(diff.fellBehind);
  const behindIndex = $derived(behind?.side === "B" ? 1 : 0);
  const facts = $derived<Fact[]>([
    {
      label: "Supply blocked",
      format: (side) => `${Math.round(side.supplyBlockedSeconds)}s`,
      worseBy: (side, other) => side.supplyBlockedSeconds - other.supplyBlockedSeconds,
      margin: SUPPLY_BLOCK_MARGIN_SECONDS,
    },
    {
      label: races.includes("Zerg") ? "Town hall idle / larvae piling" : "Town hall idle",
      format: (side) => (side.productionIdleShare === null ? "–" : percent(side.productionIdleShare * 100)),
      worseBy: (side, other) =>
        side.productionIdleShare === null || other.productionIdleShare === null
          ? null
          : side.productionIdleShare - other.productionIdleShare,
      margin: IDLE_MARGIN,
    },
    {
      label: "Average bank",
      format: (side) => (side.averageBank === null ? "–" : String(side.averageBank)),
      worseBy: (side, other) =>
        side.averageBank === null || other.averageBank === null ? null : side.averageBank - other.averageBank,
      margin: BANK_MARGIN,
    },
    {
      label: "Workers at the start",
      format: (side) => String(side.workers),
      worseBy: (side, other) => other.workers - side.workers,
      margin: WORKER_MARGIN,
    },
  ]);

  function isWorse(fact: Fact, index: number): boolean {
    if (behind === null || index !== behindIndex) return false;
    const [own, other] = index === 0 ? [behind.a, behind.b] : [behind.b, behind.a];
    const worseBy = fact.worseBy(own, other);
    return worseBy !== null && worseBy >= fact.margin;
  }

  function span([start, end]: [number, number]): string {
    return `${gameTime(start)}–${gameTime(end)}`;
  }
</script>

<section class="panel summary" aria-label="Build differences">
  <h3 class="heading">Build differences</h3>

  <p>
    {#if diff.split === null}
      Both made the same things while both games ran.
    {:else}
      {@const made = [diff.split.aOnly, diff.split.bOnly].flatMap((only, index) => (only === null ? [] : [{ only, index }]))}
      Builds split at <strong>{gameTime(diff.split.atSeconds)}</strong>:
      {#each made as { only, index }, position (index)}{position > 0 ? ", " : ""}<strong style:color={colors[index]}
          >{SIDE_NAMES[index]}</strong
        >{" made "}{only.name} ({gameTime(only.seconds)}){/each}{made.length === 1 ? ", which the other never did." : "."}
    {/if}
  </p>

  {#if behind === null}
    <p class="muted">Neither fell clearly behind on the bases and tech both took.</p>
  {:else}
    <p>
      <strong style:color={colors[behindIndex]}>{behind.side}</strong>
      fell <strong>{Math.round(behind.lostSeconds)} s</strong> behind between
      {behind.from ?? "the start"} and {behind.to}
      <span class="muted">(A {span(behind.aWindow)}, B {span(behind.bWindow)})</span>. Meanwhile:
    </p>
    <table class="data-table facts">
      <thead>
        <tr>
          <th></th>
          {#each SIDE_NAMES as name, index (name)}<th class="num" style:color={colors[index]}>{name}</th>{/each}
        </tr>
      </thead>
      <tbody>
        {#each facts as fact (fact.label)}
          <tr>
            <td>{fact.label}</td>
            {#each [behind.a, behind.b] as side, index (index)}
              <td class="num" class:worse={isWorse(fact, index)}>{fact.format(side)}</td>
            {/each}
          </tr>
        {/each}
      </tbody>
    </table>
  {/if}
</section>

<style>
  .summary {
    padding: var(--space-2) var(--space-3);
  }
  .summary h3 {
    margin: 0 0 var(--space-2);
  }
  p {
    margin: 0 0 var(--space-2);
  }
  .facts {
    width: auto;
  }
  .facts .num {
    min-width: 56px;
  }
  .worse {
    color: var(--warn);
  }
</style>
