<script lang="ts">
  import type { ArmyView, Fight, FightSide } from "./api";
  import { gameTime } from "./format";
  import TimeChart from "./TimeChart.svelte";
  import { CHART } from "./theme";

  let {
    army,
    ownLabel,
    enemyLabel,
    chartHeight,
    decidingFight = null,
  }: {
    army: ArmyView;
    ownLabel: string;
    enemyLabel: string;
    chartHeight: number;
    /** Index into `army.fights` of the fight that decided the game, marked in the list. */
    decidingFight?: number | null;
  } = $props();

  const VERDICT_TEXT: Record<Fight["verdict"], string> = { won: "Won", lost: "Lost", even: "Even" };
  const VERDICT_CLASS: Record<Fight["verdict"], string> = { won: "win", lost: "loss", even: "muted" };

  const plural = (count: number, word: string) => `${count} ${word}${count === 1 ? "" : "s"}`;

  /** "12 Zergling, 3 Queen · 2 workers"; workers and buildings only when some were lost. */
  function lossesText(side: FightSide): string {
    const parts = [side.unitsLost.map((lost) => `${lost.count} ${lost.name}`).join(", ")];
    if (side.workersLost > 0) parts.push(plural(side.workersLost, "worker"));
    if (side.structuresLost > 0) parts.push(plural(side.structuresLost, "building"));
    return parts.filter((part) => part !== "").join(" · ") || "no units";
  }

  /** Killer types named in a row; the rest are in the tooltip. */
  const SHOWN_KILLERS = 4;

  /** "7 Lurker, 3 Hydralisk": what did the killing. */
  function killersText(side: FightSide): string {
    const shown = side.killedBy.slice(0, SHOWN_KILLERS).map((killer) => `${killer.count} ${killer.name}`);
    return shown.join(", ") + (side.killedBy.length > SHOWN_KILLERS ? ", …" : "");
  }

  /** One line per lost type and killer: "7 Zealot to Lurker". */
  function lossesToText(side: FightSide): string {
    return side.lossesTo
      .map((loss) => `${loss.count} ${loss.name} to ${loss.killer ?? "unknown"}`)
      .join("\n");
  }

  const fightRanges = $derived(
    army.fights.map((fight) => ({ startSeconds: fight.startSeconds, endSeconds: fight.endSeconds })),
  );
</script>

<TimeChart
  title="Army value (resources)"
  height={chartHeight}
  seconds={army.seconds}
  lines={[
    { label: ownLabel, values: army.ownValue, color: CHART.accent },
    { label: enemyLabel, values: army.enemyValue, color: CHART.enemy },
  ]}
  bands={{ ranges: fightRanges, color: CHART.fightBand }}
/>

<section class="panel fights" aria-label="Fights">
  <h3 class="heading">
    Fights<span class="hint">army resources lost; army value before → after</span>
  </h3>
  {#if army.fights.length === 0}
    <p class="muted">No fights: the armies never traded 400 resources' worth at once.</p>
  {:else}
    <table class="data-table">
      <thead>
        <tr>
          <th>Time</th>
          <th>Trade</th>
          <th title={ownLabel}>{ownLabel}</th>
          <th title={enemyLabel}>{enemyLabel}</th>
        </tr>
      </thead>
      <tbody>
        {#each army.fights as fight, index (fight.startSeconds)}
          <tr>
            <td class="nowrap num">{gameTime(fight.startSeconds)}–{gameTime(fight.endSeconds)}</td>
            <td>
              <span class={VERDICT_CLASS[fight.verdict]}>{VERDICT_TEXT[fight.verdict]}</span>
              {#if index === decidingFight}<div class="chip" title="The fight that turned the game for good">Decided</div>{/if}
            </td>
            {#each [fight.own, fight.enemy] as side, index (index)}
              <td class="side">
                <span class="num">{side.armyLost} lost</span>
                <span class="muted num">· {side.armyBefore} → {side.armyAfter}</span>
                <div class="muted units">{lossesText(side)}</div>
                {#if side.killedBy.length > 0}
                  <div class="units killers" title={lossesToText(side)}>
                    <span class="muted">killed by</span> {killersText(side)}
                  </div>
                {/if}
              </td>
            {/each}
          </tr>
        {/each}
      </tbody>
    </table>
  {/if}
</section>

<style>
  .fights {
    padding: var(--space-2) var(--space-3);
  }
  .fights p {
    margin: 0;
  }
  th,
  td {
    padding: 4px 8px 4px 0;
    vertical-align: top;
  }
  /* The two sides share the width left after time and trade. */
  th:nth-child(n + 3) {
    width: 50%;
    max-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .units {
    font-size: 12px;
  }
  /* Its tooltip breaks the losses down by killer. */
  .killers {
    cursor: help;
  }
</style>
