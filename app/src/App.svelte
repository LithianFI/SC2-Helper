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
  import { includedGames as filterGames, recencyLabel } from "./lib/filters";
  import SettingsPage from "./lib/SettingsPage.svelte";
  import StatusBar from "./lib/StatusBar.svelte";
  import GameTable from "./lib/GameTable.svelte";
  import GamePage from "./lib/GamePage.svelte";
  import LivePanel from "./lib/LivePanel.svelte";
  import TrendsPage from "./lib/TrendsPage.svelte";
  import ProPage from "./lib/ProPage.svelte";
  import BuildsPage from "./lib/BuildsPage.svelte";
  import OpponentsPage from "./lib/OpponentsPage.svelte";

  const ALL_MATCHUPS = "all";
  const ALL_OPENINGS = "all";

  /** Filter value for a tag: whose tag it is plus its name, e.g. "opponent:Proxy". */
  const openingKey = (isOwn: boolean, name: string) => `${isOwn ? "own" : "opponent"}:${name}`;

  let status = $state<LibraryStatus | null>(null);
  let games = $state<GameRow[]>([]);
  /** Reference (pro) games, one row per player, for benchmarks. */
  let proRows = $state<GameRow[]>([]);
  let loadError = $state<string | null>(null);
  let showOtherGames = $state(false);
  let matchup = $state(ALL_MATCHUPS);
  let opening = $state(ALL_OPENINGS);
  let selectedGameId = $state<number | null>(null);
  type Tab = "games" | "trends" | "opponents" | "pro" | "builds" | "live" | "settings";
  let tab = $state<Tab>("games");
  let buildsPage = $state<BuildsPage | undefined>();
  /** The player open on the Opponents tab. */
  let opponentToon = $state<string | null>(null);
  let filters = $state<GameFilters>({ includeTeamGames: false, hiddenMatchups: [], recency: { kind: "all" } });

  // What the settings include; the Settings page itself sees every game.
  // "Now" is read when games or settings change, which is often enough for a range in days.
  const includedGames = $derived(filterGames(games, filters, Date.now() / 1000));
  const rangeLabel = $derived(recencyLabel(filters.recency));
  const matchups = $derived(
    [...new Set(includedGames.filter((game) => game.kind === "played").map((game) => game.matchup ?? ""))]
      .filter(Boolean)
      .sort(),
  );
  const openings = $derived(
    (["opponent", "own"] as const).map((side) => ({
      side,
      names: [
        ...new Set(
          includedGames.flatMap((game) =>
            game.tags.filter((tag) => tag.isOwn === (side === "own")).map((tag) => tag.name),
          ),
        ),
      ].sort(),
    })),
  );
  const visibleGames = $derived(
    includedGames.filter(
      (game) =>
        (showOtherGames || game.kind === "played") &&
        (matchup === ALL_MATCHUPS || game.matchup === matchup) &&
        (opening === ALL_OPENINGS || game.tags.some((tag) => openingKey(tag.isOwn, tag.name) === opening)),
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

  /** Leaving the Builds tab asks first if it has unsaved edits. */
  function selectTab(next: Tab) {
    if (tab === "builds" && next !== "builds" && buildsPage) buildsPage.leaveDraft(() => (tab = next));
    else tab = next;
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
  <button class:active={tab === "games"} onclick={() => selectTab("games")}>Games</button>
  <button class:active={tab === "trends"} onclick={() => selectTab("trends")}>Trends</button>
  <button class:active={tab === "opponents"} onclick={() => selectTab("opponents")}>Opponents</button>
  <button class:active={tab === "pro"} onclick={() => selectTab("pro")}>Reference</button>
  <button class:active={tab === "builds"} onclick={() => selectTab("builds")}>Builds</button>
  <button class:active={tab === "live"} onclick={() => selectTab("live")}>Live</button>
  <button class:active={tab === "settings"} onclick={() => selectTab("settings")}>Settings</button>
</StatusBar>

{#if tab === "live"}
  <LivePanel />
{:else if tab === "trends"}
  <TrendsPage games={includedGames} {proRows} {rangeLabel} />
{:else if tab === "opponents"}
  <OpponentsPage
    bind:selectedToon={opponentToon}
    onOpenGame={(id) => {
      selectedGameId = id;
      tab = "games";
    }}
  />
{:else if tab === "builds"}
  <BuildsPage bind:this={buildsPage} />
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
      onOpenOpponent={(toon) => {
        opponentToon = toon;
        tab = "opponents";
      }}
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
        Opening
        <select bind:value={opening}>
          <option value={ALL_OPENINGS}>All</option>
          {#each openings as group (group.side)}
            <optgroup label={group.side === "own" ? "Yours" : "Opponent's"}>
              {#each group.names as name (name)}
                <option value={openingKey(group.side === "own", name)}>{name}</option>
              {/each}
            </optgroup>
          {/each}
        </select>
      </label>
      <label>
        <input type="checkbox" bind:checked={showOtherGames} />
        Show observed games, games vs AI and games without an opponent
      </label>
      <span class="count">{visibleGames.length} games{#if rangeLabel}{" "}· {rangeLabel}{/if}</span>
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
