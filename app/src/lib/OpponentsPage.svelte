<script lang="ts">
  import { onMount } from "svelte";
  import { listOpponents, opponentGames, type OpponentGameRow, type OpponentRow } from "./api";
  import { endedAt, gameTime } from "./format";
  import OpponentNotes from "./OpponentNotes.svelte";
  import TagChips from "./TagChips.svelte";

  /** `selectedToon` opens that opponent, e.g. when coming from a game page. */
  let {
    selectedToon = $bindable(null),
    onOpenGame,
  }: { selectedToon?: string | null; onOpenGame: (gameId: number) => void } = $props();

  type SortOrder = "recent" | "games" | "name";

  let opponents = $state<OpponentRow[]>([]);
  let games = $state<OpponentGameRow[]>([]);
  let search = $state("");
  let sortOrder = $state<SortOrder>("recent");
  let isLoaded = $state(false);
  let error = $state<string | null>(null);

  const selected = $derived(opponents.find((opponent) => opponent.toon === selectedToon) ?? null);
  const shown = $derived(sorted(opponents.filter((opponent) => matches(opponent, search)), sortOrder));

  function matches(opponent: OpponentRow, text: string): boolean {
    const wanted = text.trim().toLowerCase();
    if (!wanted) return true;
    return [opponent.name, ...opponent.otherNames, ...opponent.labels, opponent.note].some((value) =>
      value.toLowerCase().includes(wanted),
    );
  }

  function sorted(rows: OpponentRow[], order: SortOrder): OpponentRow[] {
    const copy = [...rows];
    if (order === "games") copy.sort((a, b) => b.games - a.games || b.lastPlayedUnix - a.lastPlayedUnix);
    else if (order === "name") copy.sort((a, b) => a.name.localeCompare(b.name));
    // "recent" is the order the list arrives in.
    return copy;
  }

  onMount(() => {
    listOpponents().then(
      (loaded) => {
        opponents = loaded;
        isLoaded = true;
      },
      (failure) => (error = String(failure)),
    );
  });

  // Each opponent's games load when they are picked.
  $effect(() => {
    const toon = selectedToon;
    games = [];
    if (toon === null) return;
    opponentGames(toon).then(
      (loaded) => {
        if (selectedToon === toon) games = loaded;
      },
      (failure) => (error = String(failure)),
    );
  });

  function updateNotes(toon: string, note: string, labels: string[]) {
    opponents = opponents.map((opponent) => (opponent.toon === toon ? { ...opponent, note, labels } : opponent));
  }
</script>

<main>
  <aside class="panel">
    <input class="search" placeholder="Search names, labels, notes" bind:value={search} />
    <label class="sort">
      Sort
      <select bind:value={sortOrder}>
        <option value="recent">Last played</option>
        <option value="games">Most games</option>
        <option value="name">Name</option>
      </select>
    </label>
    <p class="muted count">{shown.length} of {opponents.length} players</p>
    <div class="list">
      {#each shown as opponent (opponent.toon)}
        <button
          class="opponent"
          class:active={opponent.toon === selectedToon}
          onclick={() => (selectedToon = opponent.toon)}
        >
          <span class="name">{opponent.name}</span>
          <span class="muted">{opponent.wins}–{opponent.losses}</span>
          {#if opponent.labels.length > 0}<span class="labels">{opponent.labels.join(", ")}</span>{/if}
        </button>
      {/each}
    </div>
  </aside>

  <section class="detail">
    {#if error}<p class="error">{error}</p>{/if}
    {#if !isLoaded}
      <p class="muted">Loading…</p>
    {:else if opponents.length === 0}
      <p class="muted">No opponents yet. Everyone you play against shows up here.</p>
    {:else if selected === null}
      <p class="muted">Pick a player on the left.</p>
    {:else}
      <div class="panel card">
        <h2>
          {#if selected.clanTag}<span class="muted">[{selected.clanTag}]</span>{/if}
          {selected.name}
          <span class="record"><span class="win">{selected.wins}</span>–<span class="loss">{selected.losses}</span></span>
        </h2>
        <p class="muted">
          {selected.races.join(", ")} · {selected.games} {selected.games === 1 ? "game" : "games"} · last
          {endedAt(selected.lastPlayedUnix)}
          {#if selected.otherNames.length > 0}{" "}· also played as {selected.otherNames.join(", ")}{/if}
        </p>
        {#if selected.commonTags.length > 0}
          <p class="openings">
            <span class="muted">Usual openings:</span>
            {#each selected.commonTags as tag (tag.name)}
              <span class="chip">{tag.name} <span class="muted">{tag.games}×</span></span>
            {/each}
          </p>
        {/if}
        {#key selected.toon}
          <OpponentNotes opponent={selected} onChange={(note, labels) => updateNotes(selected.toon, note, labels)} />
        {/key}
      </div>

      <div class="panel games">
        <h3 class="heading">Games</h3>
        <table>
          <colgroup>
            <col class="date-column" />
            <col />
            <col class="result-column" />
            <col class="length-column" />
            <col class="opening-column" />
          </colgroup>
          <thead>
            <tr><th>Date</th><th>Map</th><th>Result</th><th class="num">Length</th><th>Their opening</th></tr>
          </thead>
          <tbody>
            {#each games as game (game.gameId)}
              <tr tabindex="0" onclick={() => onOpenGame(game.gameId)} onkeydown={(event) => event.key === "Enter" && onOpenGame(game.gameId)}>
                <td>{endedAt(game.endedAtUnix)}</td>
                <td class="cut" title={`${game.map} · ${game.matchup} · as ${game.name}`}>{game.map} · {game.matchup}</td>
                <td class={game.result.toLowerCase()}>{game.result}</td>
                <td class="num">{gameTime(game.durationSeconds)}</td>
                <td class="cut"><TagChips tags={game.tags} /></td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    {/if}
  </section>
</main>

<style>
  main {
    padding: 12px 16px;
    display: grid;
    grid-template-columns: 260px minmax(0, 1fr);
    gap: 16px;
    align-items: start;
  }
  aside {
    padding: 8px 10px;
    display: flex;
    flex-direction: column;
    gap: 6px;
    /* The list scrolls inside the window instead of stretching the page. */
    position: sticky;
    top: 8px;
    max-height: calc(100vh - 90px);
    box-sizing: border-box;
  }
  .search {
    font: inherit;
    color: inherit;
    background: var(--panel-solid);
    border: 1px solid var(--border);
    border-radius: 3px;
    padding: 4px 8px;
  }
  .sort {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .count {
    margin: 0;
    font-size: 12px;
  }
  .list {
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .opponent {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    gap: 0 8px;
    text-align: left;
    border-color: transparent;
    background: transparent;
  }
  .opponent.active {
    border-color: var(--accent);
  }
  .name,
  .labels {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .labels {
    grid-column: 1 / -1;
    font-size: 12px;
    color: var(--warn);
  }
  .detail {
    display: flex;
    flex-direction: column;
    gap: 12px;
    min-width: 0;
  }
  .card {
    padding: 10px 14px;
  }
  h2 {
    margin: 0 0 4px;
    font-size: 18px;
    font-weight: 500;
  }
  .record {
    margin-left: 8px;
    font-size: 15px;
  }
  .card p {
    margin: 0 0 8px;
  }
  .chip {
    display: inline-block;
    font-size: 12px;
    border: 1px solid var(--border);
    border-radius: 3px;
    padding: 0 5px;
    margin-left: 4px;
  }
  .games {
    padding: 8px 12px;
  }
  table {
    width: 100%;
    border-collapse: collapse;
    table-layout: fixed;
  }
  .date-column {
    width: 11em;
  }
  .result-column {
    width: 5em;
  }
  .length-column {
    width: 5em;
  }
  .opening-column {
    width: 40%;
  }
  th {
    text-align: left;
    font-size: 11px;
    font-weight: 600;
    letter-spacing: 0.1em;
    text-transform: uppercase;
    color: var(--muted);
    padding: 4px;
  }
  td {
    padding: 4px;
    border-bottom: 1px solid rgba(29, 54, 88, 0.6);
    white-space: nowrap;
  }
  .cut {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  tbody tr:hover,
  tbody tr:focus-visible {
    background: rgba(40, 90, 160, 0.18);
    cursor: pointer;
    outline: none;
  }
  .num {
    text-align: right;
    font-variant-numeric: tabular-nums;
  }
  .muted {
    color: var(--muted);
  }
  .win {
    color: var(--win);
  }
  .loss {
    color: var(--loss);
  }
  .error {
    color: var(--loss);
  }
</style>
