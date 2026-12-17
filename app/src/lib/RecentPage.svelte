<script lang="ts">
  import type { GameRow } from "./api";
  import RecentGames from "./RecentGames.svelte";
  import ReviewQueue, { REVIEW_WINDOW } from "./ReviewQueue.svelte";
  import SessionCard from "./SessionCard.svelte";
  import type { Session } from "./session";
  import { benchmarkLookup } from "./trends";

  /** `games`: what the settings include, whole games, newest first; `proRows` likewise whole games. */
  let {
    games,
    proRows,
    session,
    onOpen,
  }: { games: GameRow[]; proRows: GameRow[]; session: Session | null; onOpen: (id: number) => void } = $props();

  const ALL = "all";
  /** Side by side: enough to see a pattern, few enough to read across at the minimum window width. */
  const COMPARED_GAMES = 5;

  let matchup = $state(ALL);

  const played = $derived(games.filter((game) => game.kind === "played"));
  const matchups = $derived([...new Set(played.map((game) => game.matchup ?? ""))].filter(Boolean).sort());
  const compared = $derived(
    played.filter((game) => matchup === ALL || game.matchup === matchup).slice(0, COMPARED_GAMES),
  );
  const proBenchmark = $derived(benchmarkLookup(proRows));
</script>

<main>
  {#if session}<SessionCard {session} />{/if}

  <section>
    <div class="head">
      <h3 class="heading">Last {COMPARED_GAMES} games</h3>
      <label>
        Matchup
        <select bind:value={matchup}>
          <option value={ALL}>All</option>
          {#each matchups as option (option)}<option value={option}>{option}</option>{/each}
        </select>
      </label>
    </div>
    {#if compared.length === 0}
      <p class="muted">No played games yet.</p>
    {:else}
      <RecentGames games={compared} {proBenchmark} {onOpen} />
    {/if}
  </section>

  <section>
    <div class="head">
      <h3 class="heading">Worth a review</h3>
      <span class="muted small">
        The losses among your last {REVIEW_WINDOW} games furthest off the pros, worst first: figures worse than three in four pro
        games in the matchup
      </span>
    </div>
    <ReviewQueue games={played} {proBenchmark} {onOpen} />
  </section>
</main>

<style>
  main {
    padding: var(--space-3) var(--space-4);
  }
  section + section {
    margin-top: var(--space-5);
  }
  .head {
    display: flex;
    align-items: center;
    gap: var(--space-4);
    margin-bottom: var(--space-2);
  }
  .head .heading {
    margin: 0;
  }
  label {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    margin-left: auto;
  }
  .small {
    font-size: 12px;
  }
</style>
