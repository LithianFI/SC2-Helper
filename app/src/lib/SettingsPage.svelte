<script lang="ts">
  import { untrack } from "svelte";
  import type { GameFilters, GameRow, LibraryStatus, MatchupTargets } from "./api";
  import WorkerTargetsSettings from "./WorkerTargetsSettings.svelte";

  const DEFAULT_DAYS = 30;
  const MAX_DAYS = 3650;
  import { isOneVsOne } from "./filters";
  import { REPLAY_MATCHUPS } from "./matchups";
  import ReplayFolderSettings from "./ReplayFolderSettings.svelte";
  import WinModelSettings from "./WinModelSettings.svelte";
  import ObsSettings from "./ObsSettings.svelte";
  import StreamSettings from "./StreamSettings.svelte";
  import type { Recap } from "./recap";
  import { MAX_TILT_STREAK } from "./session";

  /** `games`: every game, unfiltered, so each matchup's games can be counted. */
  let {
    status,
    games,
    filters,
    onChange,
    tiltStreak,
    onTiltStreakChange,
    workerTargets,
    onWorkerTargetsChange,
    recap,
  }: {
    status: LibraryStatus | null;
    games: GameRow[];
    filters: GameFilters;
    onChange: (next: GameFilters) => void;
    tiltStreak: number;
    onTiltStreakChange: (next: number) => void;
    workerTargets: MatchupTargets[];
    onWorkerTargetsChange: (next: MatchupTargets[]) => void;
    /** The latest game, for the stream card's test. */
    recap: Recap | null;
  } = $props();

  const matchupCounts = $derived.by(() => {
    const counts = new Map<string, number>();
    for (const game of games) {
      if (game.kind !== "played" || !game.matchup || !isOneVsOne(game.matchup)) continue;
      counts.set(game.matchup, (counts.get(game.matchup) ?? 0) + 1);
    }
    // Every matchup, so another race can be set up before its first game; played ones first.
    const unplayed = REPLAY_MATCHUPS.filter((matchup) => !counts.has(matchup)).map((matchup) => [matchup, 0] as const);
    return [...[...counts].sort(([a], [b]) => a.localeCompare(b)), ...unplayed];
  });
  const teamGameCount = $derived(
    games.filter((game) => game.kind === "played" && game.matchup && !isOneVsOne(game.matchup)).length,
  );

  // Typed days are kept here until valid, so clearing the field does not reset the setting.
  // Read once: the page opens after the saved settings have loaded.
  let typedDays = $state<number | null>(
    untrack(() => (filters.recency.kind === "days" ? filters.recency.count : DEFAULT_DAYS)),
  );
  const isDaysValid = $derived(
    typedDays !== null && Number.isInteger(typedDays) && typedDays >= 1 && typedDays <= MAX_DAYS,
  );

  function setAllTime() {
    onChange({ ...filters, recency: { kind: "all" } });
  }

  function setDays() {
    if (isDaysValid && typedDays !== null) onChange({ ...filters, recency: { kind: "days", count: typedDays } });
  }

  // Typed phase starts, applied once they read right (mid at least 1, late after mid).
  let typedMid = $state<number | null>(untrack(() => filters.gamePhases.midFromMinute));
  let typedLate = $state<number | null>(untrack(() => filters.gamePhases.lateFromMinute));
  const isWholeMinute = (value: number | null): value is number => value !== null && Number.isInteger(value);
  const phasesProblem = $derived(
    !isWholeMinute(typedMid) || !isWholeMinute(typedLate) || typedMid < 1 || typedLate <= typedMid
      ? "The mid game starts at minute 1 or later, and the late game after it."
      : null,
  );

  function setPhases() {
    if (phasesProblem !== null || typedMid === null || typedLate === null) return;
    onChange({ ...filters, gamePhases: { midFromMinute: typedMid, lateFromMinute: typedLate } });
  }

  function toggleMatchup(matchup: string, isShown: boolean) {
    const hidden = filters.hiddenMatchups.filter((item) => item !== matchup);
    onChange({ ...filters, hiddenMatchups: isShown ? hidden : [...hidden, matchup] });
  }
</script>

<main>
  <ReplayFolderSettings {status} />

  <section class="panel">
    <h3 class="heading">Game modes</h3>
    <label><input type="checkbox" checked disabled /> 1v1</label>
    <label>
      <input
        type="checkbox"
        checked={filters.includeTeamGames}
        onchange={(event) => onChange({ ...filters, includeTeamGames: event.currentTarget.checked })}
      />
      Team games (2v2 and up) <span class="muted">{teamGameCount} played</span>
    </label>
  </section>

  <section class="panel">
    <h3 class="heading">1v1 matchups</h3>
    {#each matchupCounts as [matchup, count] (matchup)}
      <label>
        <input
          type="checkbox"
          checked={!filters.hiddenMatchups.includes(matchup)}
          onchange={(event) => toggleMatchup(matchup, event.currentTarget.checked)}
        />
        {matchup} <span class="muted">{count} played</span>
      </label>
    {/each}
  </section>

  <section class="panel">
    <h3 class="heading">Time range</h3>
    <label>
      <input type="radio" name="recency" checked={filters.recency.kind === "all"} onchange={setAllTime} />
      All games
    </label>
    <label>
      <input type="radio" name="recency" checked={filters.recency.kind === "days"} onchange={setDays} />
      Only the last
      <input
        class="days"
        type="number"
        min="1"
        max={MAX_DAYS}
        bind:value={typedDays}
        oninput={() => filters.recency.kind === "days" && setDays()}
      />
      days
      {#if !isDaysValid}<span class="error">1 to {MAX_DAYS}</span>{/if}
    </label>
    <p class="muted hint">My stats' "Last 20 / 50" choice picks from the games in this range.</p>
  </section>

  <section class="panel">
    <h3 class="heading">Game phases</h3>
    <div class="phases">
      <label>
        Mid game from minute
        <input class="days" type="number" min="1" bind:value={typedMid} oninput={setPhases} />
      </label>
      <label>
        Late game from minute
        <input class="days" type="number" min="2" bind:value={typedLate} oninput={setPhases} />
      </label>
    </div>
    {#if phasesProblem}<span class="error">{phasesProblem}</span>{/if}
    <p class="muted hint">
      For the "Game time" choice on the Games, My stats and game pages: early, mid or late game, or the whole game.
    </p>
  </section>

  <p class="muted">
    These choose what the Games and My stats tabs show. Every replay is still imported, so changes apply
    straight away.
  </p>

  <WorkerTargetsSettings
    targets={workerTargets}
    playedMatchups={matchupCounts.filter(([, count]) => count > 0).map(([matchup]) => matchup)}
    onChange={onWorkerTargetsChange}
  />

  <section class="panel">
    <h3 class="heading">Breaks</h3>
    <label>
      Suggest a break after
      <select value={tiltStreak} onchange={(event) => onTiltStreakChange(Number(event.currentTarget.value))}>
        <option value={0}>never</option>
        {#each Array.from({ length: MAX_TILT_STREAK - 1 }, (_, index) => index + 2) as count (count)}
          <option value={count}>{count}</option>
        {/each}
      </select>
      losses in a row
    </label>
    <p class="muted hint">Shown on the Games and Live tabs while the session is going on; never spoken.</p>
  </section>

  <StreamSettings {recap} />

  <ObsSettings />

  <WinModelSettings {status} />

</main>

<style>
  main {
    padding: var(--space-3) var(--space-4);
    max-width: 720px;
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
  }
  .phases {
    display: flex;
    gap: var(--space-5);
  }
  section {
    padding: var(--space-3) var(--space-4);
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }
  label {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }
  .days {
    width: 5em;
  }
  .hint {
    margin: 0;
    font-size: 12px;
  }
</style>
