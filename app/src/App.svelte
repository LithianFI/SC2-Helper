<script lang="ts">
  import { onMount } from "svelte";
  import {
    gameFilters,
    libraryStatus,
    listGames,
    listReferenceRows,
    onLibraryChanged,
    setGameFilters,
    type GameFilters,
    type GameRow,
    type LibraryStatus,
  } from "./lib/api";
  import { isIncluded } from "./lib/filters";
  import SettingsPage from "./lib/SettingsPage.svelte";
  import StatusBar from "./lib/StatusBar.svelte";
  import GameTable from "./lib/GameTable.svelte";
  import GamePage from "./lib/GamePage.svelte";
  import LivePanel from "./lib/LivePanel.svelte";
  import TrendsPage from "./lib/TrendsPage.svelte";
  import ProPage from "./lib/ProPage.svelte";
  import BuildsPage from "./lib/BuildsPage.svelte";

  const ALL_MATCHUPS = "all";

  let status = $state<LibraryStatus | null>(null);
  let games = $state<GameRow[]>([]);
  /** Pro games, one row per player, for benchmarks. */
  let proRows = $state<GameRow[]>([]);
  let loadError = $state<string | null>(null);
  let showOtherGames = $state(false);
  let matchup = $state(ALL_MATCHUPS);
  let selectedGameId = $state<number | null>(null);
  let tab = $state<"games" | "trends" | "pro" | "builds" | "live" | "settings">("games");
  let filters = $state<GameFilters>({ includeTeamGames: false, hiddenMatchups: [] });

  // What the settings include; the Settings page itself sees every game.
  const includedGames = $derived(games.filter((game) => isIncluded(game, filters)));
  const matchups = $derived(
    [...new Set(includedGames.filter((game) => game.kind === "played").map((game) => game.matchup ?? ""))]
      .filter(Boolean)
      .sort(),
  );
  const visibleGames = $derived(
    includedGames.filter(
      (game) =>
        (showOtherGames || game.kind === "played") &&
        (matchup === ALL_MATCHUPS || game.matchup === matchup),
    ),
  );

  async function refresh() {
    try {
      [games, proRows] = await Promise.all([listGames(), listReferenceRows()]);
      loadError = null;
    } catch (error) {
      loadError = String(error);
    }
  }

  function changeFilters(next: GameFilters) {
    filters = next;
    setGameFilters(next).catch((error) => (loadError = String(error)));
  }

  onMount(() => {
    gameFilters().then((saved) => (filters = saved), (error) => (loadError = String(error)));
    const unlisten = onLibraryChanged((next) => {
      status = next;
      refresh();
    });
    libraryStatus().then((current) => (status = current), (error) => (loadError = String(error)));
    refresh();
    return () => {
      unlisten.then((stop) => stop());
    };
  });
</script>

<StatusBar {status}>
  <button class:active={tab === "games"} onclick={() => (tab = "games")}>Games</button>
  <button class:active={tab === "trends"} onclick={() => (tab = "trends")}>Trends</button>
  <button class:active={tab === "pro"} onclick={() => (tab = "pro")}>Pro</button>
  <button class:active={tab === "builds"} onclick={() => (tab = "builds")}>Builds</button>
  <button class:active={tab === "live"} onclick={() => (tab = "live")}>Live</button>
  <button class:active={tab === "settings"} onclick={() => (tab = "settings")}>Settings</button>
</StatusBar>

{#if tab === "live"}
  <LivePanel />
{:else if tab === "trends"}
  <TrendsPage games={includedGames} {proRows} />
{:else if tab === "builds"}
  <BuildsPage />
{:else if tab === "pro"}
  <ProPage {status} />
{:else if tab === "settings"}
  <SettingsPage {games} {filters} onChange={changeFilters} />
{:else if selectedGameId !== null}
  {#key selectedGameId}
    <GamePage
      gameId={selectedGameId}
      onBack={() => (selectedGameId = null)}
      row={games.find((game) => game.id === selectedGameId) ?? null}
      {proRows}
    />
  {/key}
{:else}
  <main>
    <div class="filters">
      <label>
        Matchup
        <select bind:value={matchup}>
          <option value={ALL_MATCHUPS}>All</option>
          {#each matchups as option (option)}
            <option value={option}>{option}</option>
          {/each}
        </select>
      </label>
      <label>
        <input type="checkbox" bind:checked={showOtherGames} />
        Show observed games, games vs AI and games without an opponent
      </label>
      <span class="count">{visibleGames.length} games</span>
    </div>

    {#if loadError}
      <p class="error">Could not load games: {loadError}</p>
    {/if}

    <div class="panel">
      <GameTable games={visibleGames} onSelect={(id) => (selectedGameId = id)} />
    </div>
  </main>
{/if}

<style>
  main {
    padding: 12px 16px;
  }
  .filters {
    display: flex;
    align-items: center;
    gap: 20px;
    margin-bottom: 12px;
  }
  label {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .count {
    margin-left: auto;
    color: var(--muted);
  }
  .error {
    color: var(--loss);
  }
</style>
