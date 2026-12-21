<script lang="ts">
  import {
    listReferenceGames,
    type GamePhases,
    type GameRow,
    type GameTime,
    type LibraryStatus,
    type ReferenceGame,
    type ReferencePlayer,
  } from "./api";
  import { endedAt, gameTime } from "./format";
  import GamePage from "./GamePage.svelte";
  import { rememberScroll } from "./scrollMemory";
  import ErrorNote from "./ErrorNote.svelte";
  import { describeFailure, type Failure } from "./errors";
  import TagChips from "./TagChips.svelte";
  import BenchmarkValues from "./BenchmarkValues.svelte";
  import OpeningTimings from "./OpeningTimings.svelte";
  import { isOneVsOne } from "./filters";

  /** `onOpenSettings`: the reference folders are chosen there. `proRows`: the same games, one row per
   * player, over the chosen game time, for the benchmark values. */
  let {
    status,
    onOpenSettings,
    proRows,
    time,
    phases,
    onTimeChange,
  }: {
    status: LibraryStatus | null;
    onOpenSettings: () => void;
    proRows: GameRow[];
    time: GameTime;
    phases: GamePhases;
    onTimeChange: (time: GameTime) => void;
  } = $props();

  type View = "values" | "openings" | "replays";
  const VIEWS: { view: View; label: string }[] = [
    { view: "values", label: "Values" },
    { view: "openings", label: "Openings" },
    { view: "replays", label: "Replays" },
  ];
  let view = $state<View>("values");

  const ALL_MATCHUPS = "all";
  const ALL_OPENINGS = "all";

  let games = $state<ReferenceGame[]>([]);
  let error = $state<Failure | null>(null);
  let matchup = $state(ALL_MATCHUPS);
  let opening = $state(ALL_OPENINGS);
  let playerSearch = $state("");
  /** The open game and whose view it shows. */
  let selected = $state<{ gameId: number; playerId: number | null } | null>(null);
  /** False until the first list arrives, so an empty list isn't mistaken for no games. */
  let isLoaded = $state(false);

  const folders = $derived(status?.referenceFolders ?? []);
  /** 1v1 only: team and free-for-all games would list matchups like "PPvTZ" and "Pv". */
  const matchups = $derived(
    [...new Set(games.flatMap((game) => game.players.map((player) => player.matchup)))].filter(isOneVsOne).sort(),
  );
  const openings = $derived(
    [...new Set(games.flatMap((game) => game.players.flatMap((player) => player.tags.map((tag) => tag.name))))].sort(),
  );
  const visibleGames = $derived(games.filter(isShown));

  function isShown(game: ReferenceGame): boolean {
    return game.players.some((player) => isMatchingPlayer(player)) && game.players.some(isSearchedPlayer);
  }

  function isSearchedPlayer(player: ReferencePlayer): boolean {
    const search = playerSearch.trim().toLowerCase();
    return search === "" || player.name.toLowerCase().includes(search);
  }

  /** Opens the game from the view of the player the filters are about: "PvT" shows the Protoss. */
  function openGame(game: ReferenceGame) {
    const player =
      game.players.find((candidate) => isMatchingPlayer(candidate) && isSearchedPlayer(candidate)) ??
      game.players.find(isMatchingPlayer);
    openPlayer(game.id, player?.playerId ?? null);
  }

  function openPlayer(gameId: number, playerId: number | null) {
    restoreScroll = rememberScroll();
    selected = { gameId, playerId };
  }

  /** Puts the list back where it was when the game page closes. */
  let restoreScroll: (() => Promise<void>) | null = null;

  function closeGame() {
    selected = null;
    restoreScroll?.();
    restoreScroll = null;
  }

  /** Matchup and opening must hold for the same player: "PvT + Blink" is a Protoss who went Blink. */
  function isMatchingPlayer(player: ReferencePlayer): boolean {
    return (
      (matchup === ALL_MATCHUPS || player.matchup === matchup) &&
      (opening === ALL_OPENINGS || player.tags.some((tag) => tag.name === opening))
    );
  }

  /** Players grouped by team, in team order. */
  function teams(game: ReferenceGame): ReferencePlayer[][] {
    const byTeam = new Map<number, ReferencePlayer[]>();
    for (const player of game.players) byTeam.set(player.team, [...(byTeam.get(player.team) ?? []), player]);
    return [...byTeam.entries()].sort(([first], [second]) => first - second).map(([, players]) => players);
  }

  async function load() {
    try {
      games = await listReferenceGames();
      error = null;
      isLoaded = true;
    } catch (failure) {
      error = describeFailure("Could not load the reference games.", failure);
    }
  }

  function clearFilters() {
    matchup = ALL_MATCHUPS;
    opening = ALL_OPENINGS;
    playerSearch = "";
  }

  function openOnEnter(event: KeyboardEvent, game: ReferenceGame) {
    if (event.key === "Enter") openGame(game);
  }

  // Reload whenever the library reports a change (imports, folders added or removed).
  $effect(() => {
    void status;
    load();
  });
</script>

{#if selected !== null}
  {#key selected}
    <GamePage
      game={{ stored: selected.gameId }}
      playerId={selected.playerId}
      backLabel="Benchmarks"
      onBack={closeGame}
    />
  {/key}
{:else}
  <main>
    <p class="muted lead">
      Replays from your reference folders, such as pro replay packs. They set the values your own games are compared
      with on the Games and My stats tabs and on game pages.
    </p>
    <div class="tab-strip views" role="tablist">
      {#each VIEWS as option (option.view)}
        <button
          role="tab"
          id="benchmarks-{option.view}-tab"
          aria-controls="benchmarks-{option.view}"
          aria-selected={view === option.view}
          class:active={view === option.view}
          onclick={() => (view = option.view)}>{option.label}</button
        >
      {/each}
    </div>

    {#if error}
      <ErrorNote failure={error} />
    {/if}

    {#if view === "values"}
      <div role="tabpanel" id="benchmarks-values" aria-labelledby="benchmarks-values-tab">
        {#if folders.length === 0}
          <p class="muted">
            No reference folders yet. <button class="link" onclick={onOpenSettings}>Add one in Settings</button>
          </p>
        {:else}
          <BenchmarkValues {proRows} {time} {phases} {onTimeChange} />
        {/if}
      </div>
    {:else if view === "openings"}
      <div role="tabpanel" id="benchmarks-openings" aria-labelledby="benchmarks-openings-tab">
        {#if folders.length === 0}
          <p class="muted">
            No reference folders yet. <button class="link" onclick={onOpenSettings}>Add one in Settings</button>
          </p>
        {:else}
          <OpeningTimings {games} onOpenGame={openPlayer} />
        {/if}
      </div>
    {:else}
      <div role="tabpanel" id="benchmarks-replays" aria-labelledby="benchmarks-replays-tab">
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
              {#each openings as option (option)}
                <option value={option}>{option}</option>
              {/each}
            </select>
          </label>
          <label>
            Player
            <input type="search" bind:value={playerSearch} placeholder="Name" />
          </label>
          <span class="count">
            {#if status?.isImporting}Importing… ·{/if}
            {visibleGames.length} games
          </span>
        </div>

        <div class="panel">
          <table class="data-table">
            <thead>
              <tr>
                <th>Date</th>
                <th>Map</th>
                <th>Players</th>
                <th title="Hover a tag for the evidence">Openings</th>
                <th class="num">Length</th>
              </tr>
            </thead>
            <tbody>
              {#each visibleGames as game (game.id)}
                <tr class="clickable" tabindex="0" onclick={() => openGame(game)} onkeydown={(event) => openOnEnter(event, game)}>
                  <td>{endedAt(game.endedAtUnix)}</td>
                  <td>{game.map}</td>
                  <td>
                    {#each teams(game) as team, index (index)}
                      <!-- Expressions keep their spaces; Svelte trims plain text at tag edges. -->
                      {#if index > 0}<span class="muted">{" vs "}</span>{/if}
                      {#each team as player, position (player.name + position)}
                        {#if position > 0}{", "}{/if}
                        <span class:win={player.result === "Win"} title={player.result}>
                          {player.name} <span class="race">{player.race.charAt(0)}</span>
                        </span>
                      {/each}
                    {/each}
                  </td>
                  <td class="openings">
                    {#each teams(game) as team, index (index)}
                      {#if index > 0}<span class="muted">{" vs "}</span>{/if}
                      {#each team as player, position (player.name + position)}
                        <TagChips tags={player.tags} />
                      {/each}
                    {/each}
                  </td>
                  <td class="num">{gameTime(game.durationSeconds)}</td>
                </tr>
              {:else}
                <tr>
                  <td colspan="5" class="empty">
                    {#if !isLoaded}
                      {error ? "Reference games could not be loaded." : "Loading reference games…"}
                    {:else if games.length === 0}
                      {#if folders.length === 0}No reference folders yet.
                        <button class="link" onclick={onOpenSettings}>Add one in Settings</button>
                      {:else if status?.isImporting}Importing replays…
                      {:else}No replays in these folders yet.{/if}
                    {:else}
                      No games match these filters.
                      <button class="link" onclick={clearFilters}>Clear filters</button>
                    {/if}
                  </td>
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
      </div>
    {/if}
  </main>
{/if}

<style>
  main {
    padding: var(--space-3) var(--space-4);
  }
  .lead {
    margin: 0 0 var(--space-2);
  }
  .views {
    margin-bottom: var(--space-3);
  }
  .filters {
    display: flex;
    align-items: center;
    gap: var(--space-5);
    margin-bottom: var(--space-3);
  }
  label {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }
  .count {
    margin-left: auto;
    color: var(--muted);
  }
  th {
    position: sticky;
    top: var(--header-height);
    background: var(--panel-solid);
    padding: 10px 12px;
    border-bottom: 1px solid var(--border-strong);
  }
  td {
    padding: 6px 12px;
    white-space: nowrap;
  }
  /* Long tag lists cut off; each tag's evidence is in its tooltip. */
  .openings {
    max-width: 300px;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .race {
    color: var(--muted);
    font-size: 12px;
  }
  .empty {
    text-align: center;
    color: var(--muted);
    padding: var(--space-6);
  }
</style>
