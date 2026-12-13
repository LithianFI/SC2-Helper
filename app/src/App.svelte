<script lang="ts">
  import { onMount } from "svelte";
  import { libraryStatus, listGames, onLibraryChanged, type GameRow, type LibraryStatus } from "./lib/api";
  import StatusBar from "./lib/StatusBar.svelte";
  import GameTable from "./lib/GameTable.svelte";
  import GamePage from "./lib/GamePage.svelte";
  import LivePanel from "./lib/LivePanel.svelte";

  const ALL_MATCHUPS = "all";

  let status = $state<LibraryStatus | null>(null);
  let games = $state<GameRow[]>([]);
  let loadError = $state<string | null>(null);
  let showOtherGames = $state(false);
  let matchup = $state(ALL_MATCHUPS);
  let selectedGameId = $state<number | null>(null);
  let tab = $state<"games" | "live">("games");

  const matchups = $derived(
    [...new Set(games.filter((game) => game.kind === "played").map((game) => game.matchup ?? ""))]
      .filter(Boolean)
      .sort(),
  );
  const visibleGames = $derived(
    games.filter(
      (game) =>
        (showOtherGames || game.kind === "played") &&
        (matchup === ALL_MATCHUPS || game.matchup === matchup),
    ),
  );

  async function refresh() {
    try {
      games = await listGames();
      loadError = null;
    } catch (error) {
      loadError = String(error);
    }
  }

  onMount(() => {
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

<StatusBar {status} />

<nav>
  <button class:active={tab === "games"} onclick={() => (tab = "games")}>Games</button>
  <button class:active={tab === "live"} onclick={() => (tab = "live")}>Live</button>
</nav>

{#if tab === "live"}
  <LivePanel />
{:else if selectedGameId !== null}
  {#key selectedGameId}
    <GamePage gameId={selectedGameId} onBack={() => (selectedGameId = null)} />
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
        Show observed games and games without an opponent
      </label>
      <span class="count">{visibleGames.length} games</span>
    </div>

    {#if loadError}
      <p class="error">Could not load games: {loadError}</p>
    {/if}

    <GameTable games={visibleGames} onSelect={(id) => (selectedGameId = id)} />
  </main>
{/if}

<style>
  nav {
    display: flex;
    gap: 4px;
    padding: 8px 16px 0;
    border-bottom: 1px solid var(--border);
  }
  nav button {
    border: none;
    border-bottom: 2px solid transparent;
    border-radius: 0;
    background: none;
    color: var(--muted);
    padding: 6px 12px;
  }
  nav button.active {
    color: var(--text);
    border-bottom-color: var(--accent);
  }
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
