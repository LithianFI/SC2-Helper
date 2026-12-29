<script lang="ts">
  import { onMount } from "svelte";
  import { rememberScroll } from "./lib/scrollMemory";
  import { open as openFileDialog } from "@tauri-apps/plugin-dialog";
  import {
    gameFilters,
    libraryStatus,
    listGames,
    listReferenceRows,
    listSorts,
    onLibraryChanged,
    onCloseRequested,
    closeMainWindow,
    onReplayDropped,
    gameKey,
    storedId,
    setGameFilters,
    setListSort,
    setStreamSession,
    setTiltStreak,
    setWorkerTargets,
    workerTargets as loadWorkerTargets,
    tiltStreak as loadTiltStreak,
    type GameFilters,
    type GameRecord,
    type GameRef,
    type GameTime,
    type LibraryStatus,
    type ListSort,
    type MatchupTargets,
    type SortedList,
  } from "./lib/api";
  import GameTimePicker from "./lib/GameTimePicker.svelte";
  import { WHOLE_GAME, minuteSpan, toRow } from "./lib/timeRange";
  import { includedGames as filterGames, settingsFilterParts } from "./lib/filters";
  import SettingsFilterNote from "./lib/SettingsFilterNote.svelte";
  import ErrorNote from "./lib/ErrorNote.svelte";
  import { describeFailure, type Failure } from "./lib/errors";
  import SettingsPage from "./lib/SettingsPage.svelte";
  import StatusBar from "./lib/StatusBar.svelte";
  import GameTable from "./lib/GameTable.svelte";
  import GamePage from "./lib/GamePage.svelte";
  import LivePanel from "./lib/LivePanel.svelte";
  import TrendsPage from "./lib/TrendsPage.svelte";
  import ProPage from "./lib/ProPage.svelte";
  import BuildsPage from "./lib/BuildsPage.svelte";
  import OpponentsPage from "./lib/OpponentsPage.svelte";
  import SortControl from "./lib/SortControl.svelte";
  import { GAME_SORT_OPTIONS, NEWEST_FIRST, sortGames } from "./lib/listSort";
  import { playedMaps } from "./lib/buildMaps";
  import { latestGameRecap } from "./lib/recap";
  import { streamNewGame } from "./lib/streamTrigger";
  import { benchmarkLookup } from "./lib/trends";
  import RecentPage from "./lib/RecentPage.svelte";
  import { DEFAULT_TILT_STREAK, latestSession, streamSessionSummary } from "./lib/session";

  const ALL_MATCHUPS = "all";
  const ALL_OPENINGS = "all";

  /** Filter value for a tag: whose tag it is plus its name, e.g. "opponent:Proxy". */
  const openingKey = (isOwn: boolean, name: string) => `${isOwn ? "own" : "opponent"}:${name}`;

  let status = $state<LibraryStatus | null>(null);
  let records = $state<GameRecord[]>([]);
  /** Reference (pro) games, one per player, for benchmarks. */
  let proRecords = $state<GameRecord[]>([]);
  /** Loading the game lists failed: shown on the Games tab, which depends on them. */
  let gamesError = $state<Failure | null>(null);
  /** Settings or library status failed: shown on every tab, as the settings tab is where it happens. */
  let appError = $state<Failure | null>(null);
  /** False until the first game list arrives, so an empty list isn't mistaken for no games. */
  let isLoaded = $state(false);
  let showOtherGames = $state(false);
  let matchup = $state(ALL_MATCHUPS);
  let opening = $state(ALL_OPENINGS);
  type Tab = "games" | "recent" | "trends" | "opponents" | "pro" | "builds" | "live" | "settings";
  /** In the order shown: Live first, as the in-game view; Settings sits apart at the end of the bar. */
  const SECTIONS: { tab: Tab; label: string }[] = [
    { tab: "live", label: "Live" },
    { tab: "games", label: "Games" },
    { tab: "recent", label: "Recent" },
    { tab: "trends", label: "My stats" },
    { tab: "opponents", label: "Opponents" },
    { tab: "builds", label: "Builds" },
    { tab: "pro", label: "Benchmarks" },
  ];
  let tab = $state<Tab>("games");
  /** The game page open on a tab, so Back returns to where it was opened from. */
  let openGames = $state<Partial<Record<Tab, GameRef>>>({});
  /** Puts each tab's list back where it was when its game page closes. */
  const restoreScrolls: Partial<Record<Tab, () => Promise<void>>> = {};

  /** Opens a game page on the current tab, keeping the list's place for Back. */
  function openGame(game: GameRef) {
    restoreScrolls[tab] = rememberScroll();
    openGames[tab] = game;
  }

  function closeGame() {
    openGames[tab] = undefined;
    restoreScrolls[tab]?.();
    delete restoreScrolls[tab];
  }
  let buildsPage = $state<BuildsPage | undefined>();
  /** The build and editor tab shown on Builds, kept while one of its games is open. */
  let buildsSelectedId = $state<string | null>(null);
  let buildsEditorTab = $state<"steps" | "reminders" | "record">("steps");
  /** The player open on the Opponents tab. */
  let opponentToon = $state<string | null>(null);
  /** The Opponents list's search and order, kept while a game page is open in its place. */
  let opponentSearch = $state("");
  let sorts = $state<Record<SortedList, ListSort>>({ ...NEWEST_FIRST });
  let filters = $state<GameFilters>({
    includeTeamGames: false,
    hiddenMatchups: [],
    recency: { kind: "all" },
    gameTime: { kind: "whole" },
    gamePhases: { midFromMinute: 6, lateFromMinute: 12 },
  });

  let workerTargets = $state<MatchupTargets[]>([]);
  const targetsFor = (matchup: string | null) =>
    workerTargets.find((entry) => entry.matchup === matchup)?.targets ?? [];

  // Figures over the chosen part of each game; pros' over the same part, so they compare.
  const span = $derived(minuteSpan(filters.gameTime, filters.gamePhases));
  const games = $derived(records.map((record) => toRow(record, span, targetsFor(record.matchup))));
  const proRows = $derived(proRecords.map((record) => toRow(record, span, targetsFor(record.matchup))));
  /** For the Recent tab and the latest game card, which sum up whole games. */
  const proWholeRows = $derived(
    proRecords.map((record) => toRow(record, WHOLE_GAME, targetsFor(record.matchup))),
  );

  // What the settings include; the Settings page itself sees every game.
  // "Now" is read when games or settings change, which is often enough for a range in days.
  const includedGames = $derived(filterGames(games, filters, Date.now() / 1000));
  /** The Recent tab and the latest game card sum up whole games, whatever part the lists show. */
  const includedWholeGames = $derived(
    filterGames(
      records.map((record) => toRow(record, WHOLE_GAME, targetsFor(record.matchup))),
      filters,
      Date.now() / 1000,
    ),
  );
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
  // From what the settings include, not the list's filters: always the game just played.
  const recap = $derived(latestGameRecap(includedWholeGames, benchmarkLookup(proWholeRows)));
  $effect(() => {
    // Nowhere on screen to show a failure: the stream simply gets no card.
    streamNewGame(recap, Date.now() / 1000).catch((error) => console.error("stream card failed:", error));
  });
  $effect(() => {
    // Kept current whether or not the session page is on, so turning it on shows the score at once.
    setStreamSession(streamSessionSummary(includedWholeGames)).catch((error) =>
      console.error("stream session failed:", error),
    );
  });
  let tiltStreak = $state(DEFAULT_TILT_STREAK);
  /** Ticks so a session stops counting as ongoing while the app sits open. */
  let nowUnix = $state(Date.now() / 1000);
  const session = $derived(latestSession(includedWholeGames, nowUnix, tiltStreak));
  const filteredGames = $derived(
    includedGames.filter(
      (game) =>
        (showOtherGames || game.kind === "played") &&
        (matchup === ALL_MATCHUPS || game.matchup === matchup) &&
        (opening === ALL_OPENINGS || game.tags.some((tag) => openingKey(tag.isOwn, tag.name) === opening)),
    ),
  );
  const visibleGames = $derived(sortGames(filteredGames, sorts.games));
  const mapsPlayed = $derived(playedMaps(records));

  async function refresh() {
    try {
      [records, proRecords] = await Promise.all([listGames(), listReferenceRows()]);
      gamesError = null;
      isLoaded = true;
    } catch (error) {
      gamesError = describeFailure("Could not load your games.", error);
    }
  }

  /** Leaving the Builds tab asks first if it has unsaved edits. */
  function selectTab(next: Tab) {
    if (tab === "builds" && next !== "builds" && buildsPage) buildsPage.leaveDraft(() => (tab = next));
    else tab = next;
  }

  function clearListFilters() {
    matchup = ALL_MATCHUPS;
    opening = ALL_OPENINGS;
    showOtherGames = true;
  }

  function openFromLive(id: number) {
    openGames.recent = { stored: id };
    selectTab("recent");
  }

  /** Shows a replay file on the Games tab without importing it. */
  function openReplayFile(path: string) {
    openGames.games = { file: path };
    selectTab("games");
  }

  async function chooseReplayFile() {
    try {
      const path = await openFileDialog({ filters: [{ name: "StarCraft II replay", extensions: ["SC2Replay"] }] });
      if (path !== null) openReplayFile(path);
    } catch (error) {
      appError = describeFailure("Could not open the file picker.", error);
    }
  }

  function openOpponent(toon: string) {
    opponentToon = toon;
    openGames.opponents = undefined;
    selectTab("opponents");
  }

  /** Saves a change already shown; a failure is shown, the change kept on screen. */
  function persist(saving: Promise<unknown>, failureSummary: string) {
    saving.then(
      () => (appError = null),
      (error) => (appError = describeFailure(failureSummary, error)),
    );
  }

  /** Loads a saved value into place; a failure is shown and the default kept. */
  function loadInto<T>(loading: Promise<T>, apply: (value: T) => void, failureSummary: string) {
    loading.then(apply, (error) => (appError = describeFailure(failureSummary, error)));
  }

  function changeFilters(next: GameFilters) {
    filters = next;
    persist(setGameFilters(next), "Could not save the settings.");
  }

  const changeGameTime = (gameTime: GameTime) => changeFilters({ ...filters, gameTime });

  function changeWorkerTargets(next: MatchupTargets[]) {
    workerTargets = next;
    persist(setWorkerTargets(next), "Could not save the worker targets.");
  }

  function changeSort(list: SortedList, next: ListSort) {
    sorts[list] = next;
    persist(setListSort(list, next), "Could not save the sort order.");
  }

  function changeTiltStreak(next: number) {
    tiltStreak = next;
    persist(setTiltStreak(next), "Could not save the settings.");
  }

  const CLOCK_TICK_MILLISECONDS = 60_000;

  onMount(() => {
    const ticker = setInterval(() => (nowUnix = Date.now() / 1000), CLOCK_TICK_MILLISECONDS);
    loadInto(listSorts(), (saved) => (sorts = saved), "Could not load the settings.");
    loadInto(loadTiltStreak(), (saved) => (tiltStreak = saved), "Could not load the settings.");
    loadInto(gameFilters(), (saved) => (filters = saved), "Could not load the settings.");
    loadInto(loadWorkerTargets(), (saved) => (workerTargets = saved), "Could not load the worker targets.");
    const unlistenDrop = onReplayDropped(openReplayFile);
    // Only sent while the Builds tab has unsaved edits; it asks as it does for tab switches.
    const unlistenClose = onCloseRequested(() => {
      const close = () => closeMainWindow().catch((error) => (appError = describeFailure("Could not close the window.", error)));
      if (buildsPage) buildsPage.leaveDraft(close);
      else close();
    });
    const unlisten = onLibraryChanged((next) => {
      // Progress only updates the status; reloading every game is kept for real changes.
      const hasNewGames = next.gamesVersion !== status?.gamesVersion;
      status = next;
      if (hasNewGames) refresh();
    });
    loadInto(libraryStatus(), (current) => (status = current), "Could not read the replay library's status.");
    refresh();
    return () => {
      clearInterval(ticker);
      unlisten.then((stop) => stop());
      unlistenDrop.then((stop) => stop());
      unlistenClose.then((stop) => stop());
    };
  });
</script>

{#snippet sectionButton(target: Tab, label: string)}
  <button
    class:active={tab === target}
    aria-current={tab === target ? "page" : undefined}
    onclick={() => selectTab(target)}>{label}</button
  >
{/snippet}

<StatusBar {status}>
  {#snippet sections()}
    {#each SECTIONS as section (section.tab)}{@render sectionButton(section.tab, section.label)}{/each}
  {/snippet}
  {#snippet end()}
    {@render sectionButton("settings", "Settings")}
  {/snippet}
</StatusBar>

{#if appError}
  <div class="app-error"><ErrorNote failure={appError} /></div>
{/if}

{#snippet gamePage(game: GameRef, backLabel: string)}
  {#key gameKey(game)}
    <GamePage
      {game}
      {backLabel}
      onBack={closeGame}
      row={games.find((candidate) => candidate.id === storedId(game)) ?? null}
      {proRows}
      onOpenOpponent={openOpponent}
      timeFilter={{ time: filters.gameTime, phases: filters.gamePhases, onChange: changeGameTime }}
      {workerTargets}
      compareChoices={games}
    />
  {/key}
{/snippet}

{#snippet noGames()}
  {#if !isLoaded}
    {gamesError ? "Games could not be loaded." : "Loading games…"}
  {:else if games.length === 0}
    {#if status?.isImporting}Importing replays…
    {:else if status && status.folders.length === 0}No StarCraft II replay folders found.
      <button class="link" onclick={() => selectTab("settings")}>Choose folders</button>
    {:else}No replays in your replay folders yet.{/if}
  {:else if includedGames.length === 0}
    No games within your settings ({settingsFilterParts(filters).join(", ")}).
    <button class="link" onclick={() => selectTab("settings")}>Change settings</button>
  {:else}
    No games match these filters.
    <button class="link" onclick={clearListFilters}>Clear filters</button>
  {/if}
{/snippet}

{#if tab === "live"}
  <!-- Its games open on the Recent tab: Live itself must stay ready for the next game. -->
  <LivePanel {session} {recap} onOpenGame={openFromLive} playedMaps={mapsPlayed} />
{:else if tab === "recent"}
  {#if openGames.recent !== undefined}
    {@render gamePage(openGames.recent, "Recent")}
  {:else}
    <RecentPage
      games={includedWholeGames}
      proRows={proWholeRows}
      {session}
      onOpen={(id) => openGame({ stored: id })}
    />
  {/if}
{:else if tab === "trends"}
  <TrendsPage
    games={includedGames}
    {proRows}
    {filters}
    onEditFilters={() => selectTab("settings")}
    onGameTimeChange={changeGameTime}
  />
{:else if tab === "opponents"}
  {#if openGames.opponents !== undefined}
    {@render gamePage(openGames.opponents, "Opponents")}
  {:else}
    <OpponentsPage
      bind:selectedToon={opponentToon}
      bind:search={opponentSearch}
      sort={sorts.opponents}
      onSortChange={(next) => changeSort("opponents", next)}
      onOpenGame={(id) => openGame({ stored: id })}
    />
  {/if}
{:else if tab === "builds"}
  {#if openGames.builds !== undefined}
    {@render gamePage(openGames.builds, "Builds")}
  {:else}
    <BuildsPage
      bind:this={buildsPage}
      bind:selectedId={buildsSelectedId}
      bind:editorTab={buildsEditorTab}
      playedMaps={mapsPlayed}
      onOpenGame={(id) => openGame({ stored: id })}
    />
  {/if}
{:else if tab === "pro"}
  <ProPage
    {status}
    onOpenSettings={() => selectTab("settings")}
    {proRows}
    time={filters.gameTime}
    phases={filters.gamePhases}
    onTimeChange={changeGameTime}
  />
{:else if tab === "settings"}
  <SettingsPage
    {status}
    {games}
    {filters}
    onChange={changeFilters}
    {tiltStreak}
    onTiltStreakChange={changeTiltStreak}
    {workerTargets}
    onWorkerTargetsChange={changeWorkerTargets}
    {recap}
  />
{:else if openGames.games !== undefined}
  {@render gamePage(openGames.games, "Games")}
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
      <GameTimePicker time={filters.gameTime} phases={filters.gamePhases} onChange={changeGameTime} />
      <SortControl sort={sorts.games} options={GAME_SORT_OPTIONS} onChange={(next) => changeSort("games", next)} />
      <label>
        <input type="checkbox" bind:checked={showOtherGames} />
        Show observed games, games vs AI and games without an opponent
      </label>
      <button onclick={chooseReplayFile} title="Look at a replay without adding it to your games; or drop one onto the window"
        >Open replay…</button
      >
      <span class="count">
        {visibleGames.length} games
        <SettingsFilterNote {filters} onEdit={() => selectTab("settings")} />
      </span>
    </div>

    {#if gamesError}
      <ErrorNote failure={gamesError} />
    {/if}

    <div class="panel">
      <GameTable games={visibleGames} {proRows} onSelect={(id) => openGame({ stored: id })} empty={noGames} />
    </div>
  </main>
{/if}

<style>
  main {
    padding: var(--space-3) var(--space-4);
  }
  .filters {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2) var(--space-5);
    margin-bottom: var(--space-3);
  }
  label {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }
  .app-error {
    padding: var(--space-2) var(--space-4) 0;
  }
  .count {
    margin-left: auto;
    display: flex;
    gap: var(--space-3);
    color: var(--muted);
  }
</style>
