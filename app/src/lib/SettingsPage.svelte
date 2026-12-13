<script lang="ts">
  import type { GameFilters, GameRow } from "./api";
  import { isOneVsOne } from "./filters";

  /** `games`: every game, unfiltered, so all played matchups can be listed. */
  let {
    games,
    filters,
    onChange,
  }: { games: GameRow[]; filters: GameFilters; onChange: (next: GameFilters) => void } = $props();

  const matchupCounts = $derived.by(() => {
    const counts = new Map<string, number>();
    for (const game of games) {
      if (game.kind !== "played" || !game.matchup || !isOneVsOne(game.matchup)) continue;
      counts.set(game.matchup, (counts.get(game.matchup) ?? 0) + 1);
    }
    return [...counts].sort(([a], [b]) => a.localeCompare(b));
  });
  const teamGameCount = $derived(
    games.filter((game) => game.kind === "played" && game.matchup && !isOneVsOne(game.matchup)).length,
  );

  function toggleMatchup(matchup: string, isShown: boolean) {
    const hidden = filters.hiddenMatchups.filter((item) => item !== matchup);
    onChange({ ...filters, hiddenMatchups: isShown ? hidden : [...hidden, matchup] });
  }
</script>

<main>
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
    {:else}
      <p class="muted">No 1v1 games yet.</p>
    {/each}
  </section>

  <p class="muted">
    These choose what the Games and Trends tabs show. Every replay is still imported, so changes apply
    straight away.
  </p>
</main>

<style>
  main {
    padding: 12px 16px;
    max-width: 560px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  section {
    padding: 10px 14px;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  label {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .muted {
    color: var(--muted);
  }
</style>
