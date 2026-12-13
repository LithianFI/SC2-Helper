<script lang="ts">
  import { open } from "@tauri-apps/plugin-dialog";
  import {
    addReferenceFolder,
    listReferenceGames,
    removeReferenceFolder,
    type LibraryStatus,
    type ReferenceGame,
    type ReferencePlayer,
  } from "./api";
  import { endedAt, gameTime } from "./format";
  import GamePage from "./GamePage.svelte";
  import TagChips from "./TagChips.svelte";

  let { status }: { status: LibraryStatus | null } = $props();

  const ALL_MATCHUPS = "all";
  const ALL_OPENINGS = "all";

  let games = $state<ReferenceGame[]>([]);
  let error = $state<string | null>(null);
  let matchup = $state(ALL_MATCHUPS);
  let opening = $state(ALL_OPENINGS);
  let playerSearch = $state("");
  let selectedGameId = $state<number | null>(null);

  const folders = $derived(status?.referenceFolders ?? []);
  const matchups = $derived(
    [...new Set(games.flatMap((game) => game.players.map((player) => player.matchup)))].sort(),
  );
  const openings = $derived(
    [...new Set(games.flatMap((game) => game.players.flatMap((player) => player.tags.map((tag) => tag.name))))].sort(),
  );
  const visibleGames = $derived(games.filter(isShown));

  function isShown(game: ReferenceGame): boolean {
    const search = playerSearch.trim().toLowerCase();
    return (
      game.players.some((player) => isMatchingPlayer(player)) &&
      (search === "" || game.players.some((player) => player.name.toLowerCase().includes(search)))
    );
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
    } catch (failure) {
      error = String(failure);
    }
  }

  async function addFolder() {
    const picked = await open({ directory: true, title: "Choose a folder of replays to compare against, e.g. a pro replay pack" });
    if (typeof picked !== "string") return;
    addReferenceFolder(picked).then(() => (error = null), (failure) => (error = String(failure)));
  }

  function removeFolder(path: string) {
    removeReferenceFolder(path).then(() => (error = null), (failure) => (error = String(failure)));
  }

  function openOnEnter(event: KeyboardEvent, id: number) {
    if (event.key === "Enter") selectedGameId = id;
  }

  // Reload whenever the library reports a change (imports, folders added or removed).
  $effect(() => {
    void status;
    load();
  });
</script>

{#if selectedGameId !== null}
  {#key selectedGameId}
    <GamePage gameId={selectedGameId} onBack={() => (selectedGameId = null)} />
  {/key}
{:else}
  <main>
    <section class="panel folders">
      <h3 class="heading">Reference replay folders</h3>
      {#each folders as folder (folder)}
        <div class="folder">
          <span class="path">{folder}</span>
          <button onclick={() => removeFolder(folder)} title="Removes its games from the library; the files stay">
            Remove
          </button>
        </div>
      {:else}
        <p class="muted">No folders yet. Subfolders are included, so a whole replay pack can be added at once.</p>
      {/each}
      <div><button onclick={addFolder}>Add folder…</button></div>
    </section>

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

    {#if error}
      <p class="error">{error}</p>
    {/if}

    <div class="panel">
      <table>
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
            <tr tabindex="0" onclick={() => (selectedGameId = game.id)} onkeydown={(event) => openOnEnter(event, game.id)}>
              <td>{endedAt(game.endedAtUnix)}</td>
              <td>{game.map}</td>
              <td>
                {#each teams(game) as team, index (index)}
                  <!-- Expressions keep their spaces; Svelte trims plain text at tag edges. -->
                  {#if index > 0}<span class="muted">{" vs "}</span>{/if}
                  {#each team as player, position (player.name + position)}
                    {#if position > 0}{", "}{/if}
                    <span class={player.result.toLowerCase()} title={player.result}>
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
            <tr><td colspan="5" class="empty">No reference games yet</td></tr>
          {/each}
        </tbody>
      </table>
    </div>
  </main>
{/if}

<style>
  main {
    padding: 12px 16px;
  }
  .folders {
    padding: 10px 14px;
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin-bottom: 12px;
  }
  .folder {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  .path {
    font-family: monospace;
    overflow-wrap: anywhere;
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
  .muted {
    color: var(--muted);
  }
  .error {
    color: var(--loss);
  }
  table {
    width: 100%;
    border-collapse: collapse;
  }
  th {
    position: sticky;
    top: 0;
    background: var(--panel-solid);
    text-align: left;
    font-size: 11px;
    font-weight: 600;
    letter-spacing: 0.1em;
    text-transform: uppercase;
    color: var(--muted);
    padding: 10px 12px;
    border-bottom: 1px solid var(--border-strong);
  }
  td {
    padding: 6px 12px;
    border-bottom: 1px solid rgba(29, 54, 88, 0.6);
    white-space: nowrap;
  }
  /* Long tag lists cut off; each tag's evidence is in its tooltip. */
  .openings {
    max-width: 300px;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  tbody tr:hover,
  tbody tr:focus-visible {
    background: rgba(40, 90, 160, 0.18);
    box-shadow: inset 2px 0 0 var(--accent);
    cursor: pointer;
    outline: none;
  }
  .num {
    text-align: right;
    font-variant-numeric: tabular-nums;
  }
  .win {
    color: var(--win);
  }
  .race {
    color: var(--muted);
    font-size: 12px;
  }
  .empty {
    text-align: center;
    color: var(--muted);
    padding: 32px;
  }
</style>
