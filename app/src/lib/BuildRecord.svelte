<script lang="ts">
  import { buildRecord, type BuildRecord, type StepRecord } from "./api";
  import ErrorNote from "./ErrorNote.svelte";
  import { describeFailure, type Failure } from "./errors";
  import { endedAt, gameTime } from "./format";
  import Info from "./Info.svelte";

  /** `isDirty`: the editor has unsaved changes, which the record (of the saved file) leaves out. */
  let {
    buildId,
    isDirty,
    onOpenGame,
  }: { buildId: string; isDirty: boolean; onOpenGame: (gameId: number) => void } = $props();

  /** Within this of the plan counts as on time: build times are whole seconds, and hands vary. */
  const ON_TIME_SECONDS = 5;
  /** Later than this, or missed in at least this share of games, is marked. */
  const LATE_SECONDS = 15;
  const MISSED_SHARE = 0.5;

  let record = $state<BuildRecord | null>(null);
  let error = $state<Failure | null>(null);
  let isWorstFirst = $state(true);

  $effect(() => {
    const id = buildId;
    let isCurrent = true;
    record = null;
    buildRecord(id).then(
      (loaded) => {
        if (!isCurrent) return;
        record = loaded;
        error = null;
      },
      (failure) => {
        if (isCurrent) error = describeFailure("Could not read this build's games.", failure);
      },
    );
    return () => (isCurrent = false);
  });

  const checkedSteps = $derived(record?.steps.filter((step) => step.isChecked) ?? []);
  const shownSteps = $derived(isWorstFirst ? [...checkedSteps].sort((a, b) => trouble(b) - trouble(a)) : checkedSteps);
  const uncheckedCount = $derived((record?.steps.length ?? 0) - checkedSteps.length);
  const winShare = $derived(
    record && record.wins + record.losses > 0 ? Math.round((record.wins / (record.wins + record.losses)) * 100) : null,
  );

  /** Missing a step outweighs any delay; then the further off, the worse. */
  function trouble(step: StepRecord): number {
    const games = step.made + step.missed;
    const missedShare = games === 0 ? 0 : step.missed / games;
    return missedShare * 1000 + Math.abs(step.medianDelaySeconds ?? 0);
  }

  function isOftenMissed(step: StepRecord): boolean {
    const games = step.made + step.missed;
    return games > 0 && step.missed / games >= MISSED_SHARE;
  }

  function isUsuallyLate(step: StepRecord): boolean {
    return (step.medianDelaySeconds ?? 0) >= LATE_SECONDS;
  }

  function usually(delay: number | null): string {
    if (delay === null) return "–";
    if (Math.abs(delay) < ON_TIME_SECONDS) return "on time";
    const rounded = Math.round(Math.abs(delay));
    return delay > 0 ? `${rounded} s late` : `${rounded} s early`;
  }
</script>

{#if error}<ErrorNote failure={error} />{/if}
{#if isDirty}
  <p class="muted note">The record checks the saved build; your unsaved changes aren't in it yet.</p>
{/if}

{#if record === null}
  {#if !error}<p class="muted">Reading your games with this build…</p>{/if}
{:else if record.games.length === 0}
  <p class="muted">
    No games with this build yet. A game counts when Live had this build loaded, or when you pick the build under
    Builds on the game's page.
  </p>
{:else}
  <div class="summary">
    <span class="record-line">
      <span class="win">{record.wins}</span>–<span class="loss">{record.losses}</span>
    </span>
    <span class="muted">
      {#if winShare !== null}{winShare}% won ·{/if}
      {record.games.length} {record.games.length === 1 ? "game" : "games"} · last {endedAt(record.games[0].endedAtUnix)}
    </span>
  </div>

  <section>
    <div class="section-head">
      <h3 class="heading">
        How the steps went
        <span class="hint">
          in your last {record.checkedGames} {record.checkedGames === 1 ? "game" : "games"}
        </span>
      </h3>
      <Info
        label="How the steps went"
        text={`Each step against when you started it in each game, as on a game page's Builds tab. “Usually” is the middle value of those games. Marked: ${LATE_SECONDS} s or more late, or missed in half the games or more.`}
      />
      <label class="sort">
        <input type="checkbox" bind:checked={isWorstFirst} />
        Worst first
      </label>
    </div>
    {#if record.unreadableGames > 0}
      <p class="muted note">
        {record.unreadableGames} {record.unreadableGames === 1 ? "replay" : "replays"} could not be read (moved or deleted).
      </p>
    {/if}
    <table class="data-table">
      <colgroup>
        <col class="time-column" />
        <col />
        <col class="usually-column" />
        <col class="missed-column" />
      </colgroup>
      <thead>
        <tr><th>Planned</th><th>Step</th><th>Usually</th><th class="num">Missed</th></tr>
      </thead>
      <tbody>
        {#each shownSteps as step, index (index)}
          {@const isLate = isUsuallyLate(step)}
          {@const isMissed = isOftenMissed(step)}
          <tr>
            <td class="num-cell">{gameTime(step.plannedSeconds)}</td>
            <td>{step.text}</td>
            <td class:warn={isLate}>
              {usually(step.medianDelaySeconds)}
              {#if isLate}<span class="flag" aria-label="worth working on">⚠&#xFE0E;</span>{/if}
            </td>
            <td class="num" class:warn={isMissed}>
              {step.missed === 0 ? "–" : `${step.missed} of ${step.made + step.missed}`}
              {#if isMissed}<span class="flag" aria-label="worth working on">⚠&#xFE0E;</span>{/if}
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
    {#if uncheckedCount > 0}
      <p class="muted note">
        {uncheckedCount} {uncheckedCount === 1 ? "step isn't" : "steps aren't"} checked: not a unit, structure or upgrade the
        checker knows.
      </p>
    {/if}
  </section>

  <section>
    <h3 class="heading">Games</h3>
    <table class="data-table">
      <colgroup>
        <col class="date-column" />
        <col />
        <col />
        <col class="result-column" />
        <col class="length-column" />
      </colgroup>
      <thead>
        <tr><th>Date</th><th>Opponent</th><th>Map</th><th>Result</th><th class="num">Length</th></tr>
      </thead>
      <tbody>
        {#each record.games as game (game.gameId)}
          <tr
            class="clickable"
            tabindex="0"
            onclick={() => onOpenGame(game.gameId)}
            onkeydown={(event) => event.key === "Enter" && onOpenGame(game.gameId)}
          >
            <td>{endedAt(game.endedAtUnix)}</td>
            <td class="cut" class:muted={game.opponent === null}>{game.opponent ?? "Computer"}</td>
            <td class="cut" title={`${game.map} · ${game.matchup}`}>{game.map}</td>
            <td class={game.result.toLowerCase()}>{game.result}</td>
            <td class="num">{gameTime(game.durationSeconds)}</td>
          </tr>
        {/each}
      </tbody>
    </table>
  </section>
{/if}

<style>
  p {
    margin: 0;
  }
  .note {
    font-size: 12px;
    margin: var(--space-2) 0;
  }
  .summary {
    display: flex;
    align-items: baseline;
    gap: var(--space-3);
    margin-bottom: var(--space-4);
  }
  .record-line {
    font-size: 20px;
    font-weight: 500;
    font-variant-numeric: tabular-nums;
  }
  section + section {
    margin-top: var(--space-5);
  }
  .section-head {
    display: flex;
    align-items: center;
    gap: var(--space-1);
    margin-bottom: var(--space-2);
  }
  .section-head .heading {
    margin: 0;
  }
  .sort {
    margin-left: auto;
    display: flex;
    align-items: center;
    gap: var(--space-1);
  }
  table {
    table-layout: fixed;
  }
  th,
  td {
    padding: 5px 6px;
  }
  .num-cell {
    font-variant-numeric: tabular-nums;
  }
  .cut {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .time-column {
    width: 6em;
  }
  .usually-column {
    width: 9em;
  }
  .missed-column {
    width: 7em;
  }
  .date-column {
    width: 13em;
  }
  .result-column {
    width: 6em;
  }
  .length-column {
    width: 5em;
  }
</style>
