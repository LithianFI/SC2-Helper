<script lang="ts">
  import type { Fight, WinChance } from "./api";
  import { gameTime } from "./format";
  import TimeChart from "./TimeChart.svelte";
  import { CHART } from "./theme";
  import { useTimeCursor } from "./timeCursor";

  /** `fights`: the game page's fights, which swings point into. */
  let {
    winChance,
    fights,
    playerLabel,
    chartHeight,
  }: { winChance: WinChance; fights: Fight[]; playerLabel: string; chartHeight: number } = $props();

  const PERCENT = 100;
  const EVEN = 50;
  const VERDICT_TEXT: Record<Fight["verdict"], string> = { won: "won", lost: "lost", even: "even" };

  const cursor = useTimeCursor();
  const percents = $derived(winChance.chance.map((chance) => chance * PERCENT));

  function changeText(change: number): string {
    const points = Math.round(change * PERCENT);
    return points > 0 ? `+${points}` : `−${-points}`;
  }

  /** What the swing came with: the fight in it, or none. */
  function causeText(fightIndex: number | null): string {
    if (fightIndex === null) return "No fight: economy and production";
    const fight = fights[fightIndex];
    return fight ? `Fight at ${gameTime(fight.startSeconds)}, ${VERDICT_TEXT[fight.verdict]}` : "";
  }

  function chanceAt(seconds: number): number {
    const index = winChance.seconds.findIndex((at) => at >= seconds);
    return percents[index === -1 ? percents.length - 1 : index];
  }
</script>

<section class="win-chance">
  <TimeChart
    title="Chance to win"
    height={chartHeight}
    seconds={winChance.seconds}
    lines={[
      { label: playerLabel, values: percents, color: CHART.accent },
      { label: "Even", values: winChance.seconds.map(() => EVEN), color: CHART.muted, isDashed: true },
    ]}
    bands={{
      ranges: winChance.swings.map((swing) => ({ startSeconds: swing.fromSeconds, endSeconds: swing.toSeconds })),
      color: CHART.fightBand,
    }}
    yRange={[0, PERCENT]}
    yUnit="%"
  />
  <p class="muted note">
    From workers, income, bank, army and resources invested, by a model
    {winChance.isCustomModel ? "recalibrated to your library" : "built in"} (Settings → Win model). It can't see
    positions or upgrades, so read it as who was ahead on paper.
  </p>
  {#if winChance.swings.length > 0}
    <table class="data-table">
      <thead>
        <tr>
          <th>Key moment</th>
          <th class="num" title="Change in {playerLabel}'s chance, in percentage points">Change</th>
          <th class="num">Chance</th>
          <th>With</th>
        </tr>
      </thead>
      <tbody>
        {#each winChance.swings as swing (swing.fromSeconds)}
          <tr
            class:clickable={cursor !== null}
            tabindex={cursor ? 0 : undefined}
            onclick={() => cursor && (cursor.seconds = Math.floor(swing.fromSeconds))}
            onkeydown={(event) => event.key === "Enter" && cursor && (cursor.seconds = Math.floor(swing.fromSeconds))}
            title={cursor ? "Show this moment in the game state and charts" : undefined}
          >
            <td>{gameTime(swing.fromSeconds)}–{gameTime(swing.toSeconds)}</td>
            <td class="num" class:win={swing.change > 0} class:loss={swing.change < 0}>{changeText(swing.change)}</td>
            <td class="num">
              {Math.round(chanceAt(swing.fromSeconds))}% → {Math.round(chanceAt(swing.toSeconds))}%
            </td>
            <td>{causeText(swing.fightIndex)}</td>
          </tr>
        {/each}
      </tbody>
    </table>
  {/if}
</section>

<style>
  .note {
    margin: var(--space-1) 0 var(--space-2);
    font-size: 12px;
  }
  td,
  th {
    padding: 4px 12px;
    white-space: nowrap;
  }
</style>
