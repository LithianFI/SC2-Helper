<script lang="ts">
  import { onMount, tick } from "svelte";
  import { listOpponents, opponentGames, type ListSort, type OpponentGameRow, type OpponentRow } from "./api";
  import { OPPONENT_SORT_OPTIONS, sortOpponents } from "./listSort";
  import SortControl from "./SortControl.svelte";
  import { endedAt, gameTime } from "./format";
  import OpponentNotes from "./OpponentNotes.svelte";
  import ErrorNote from "./ErrorNote.svelte";
  import { describeFailure, type Failure } from "./errors";
  import TagChips from "./TagChips.svelte";

  /** `selectedToon` opens that opponent, e.g. when coming from a game page. It and `search` are
   * bindable so the parent keeps them while a game page replaces this one; it saves `sort`. */
  let {
    selectedToon = $bindable(null),
    search = $bindable(""),
    sort,
    onSortChange,
    onOpenGame,
  }: {
    selectedToon?: string | null;
    search?: string;
    sort: ListSort;
    onSortChange: (next: ListSort) => void;
    onOpenGame: (gameId: number) => void;
  } = $props();

  let opponents = $state<OpponentRow[]>([]);
  let games = $state<OpponentGameRow[]>([]);
  let isLoaded = $state(false);
  let error = $state<Failure | null>(null);
  let list = $state<HTMLDivElement | undefined>();

  const selected = $derived(opponents.find((opponent) => opponent.toon === selectedToon) ?? null);
  const shown = $derived(sortOpponents(opponents.filter((opponent) => matches(opponent, search)), sort));

  function matches(opponent: OpponentRow, text: string): boolean {
    const wanted = text.trim().toLowerCase();
    if (!wanted) return true;
    return [opponent.name, ...opponent.otherNames, ...opponent.labels, opponent.note].some((value) =>
      value.toLowerCase().includes(wanted),
    );
  }

  /** The list is rebuilt when a game page closes, losing its own scroll: centre the picked
   * player instead. Not `scrollIntoView`, which would also scroll the window. */
  async function showSelected() {
    await tick();
    const active = list?.querySelector<HTMLElement>(".active");
    if (!list || !active) return;
    const offset = active.offsetTop - list.offsetTop;
    list.scrollTop = offset - (list.clientHeight - active.offsetHeight) / 2;
  }

  onMount(() => {
    listOpponents().then(
      (loaded) => {
        opponents = loaded;
        isLoaded = true;
        showSelected();
      },
      (failure) => (error = describeFailure("Could not load your opponents.", failure)),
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
      (failure) => (error = describeFailure("Could not load this player's games.", failure)),
    );
  });

  function updateNotes(toon: string, note: string, labels: string[]) {
    opponents = opponents.map((opponent) => (opponent.toon === toon ? { ...opponent, note, labels } : opponent));
  }
</script>

<main>
  <aside class="panel">
    <input class="search" placeholder="Search names, labels, notes" bind:value={search} />
    <SortControl {sort} options={OPPONENT_SORT_OPTIONS} onChange={onSortChange} />
    <p class="muted count">{shown.length} of {opponents.length} players</p>
    <div class="list" bind:this={list}>
      {#each shown as opponent (opponent.toon)}
        <button
          class="list-item opponent"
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
    {#if error}<ErrorNote failure={error} />{/if}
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
          {selected.races.join(", ")} · {selected.games} {selected.games === 1 ? "game" : "games"}
          {#if selected.mmr !== null}· MMR {selected.mmr}{/if} · last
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
        <table class="data-table">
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
              <tr class="clickable" tabindex="0" onclick={() => onOpenGame(game.gameId)} onkeydown={(event) => event.key === "Enter" && onOpenGame(game.gameId)}>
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
    padding: var(--space-3) var(--space-4);
    display: grid;
    grid-template-columns: 260px minmax(0, 1fr);
    gap: var(--space-4);
    align-items: start;
  }
  aside {
    padding: var(--space-2) var(--space-3);
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    /* The list scrolls inside the window instead of stretching the page. */
    position: sticky;
    top: calc(var(--header-height) + var(--space-2));
    max-height: calc(100vh - var(--header-height) - 2 * var(--space-2));
    box-sizing: border-box;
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
    gap: 0 var(--space-2);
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
    gap: var(--space-3);
    min-width: 0;
  }
  .card {
    padding: var(--space-3) var(--space-4);
  }
  h2 {
    margin: 0 0 var(--space-1);
    font-size: 18px;
    font-weight: 500;
  }
  .record {
    margin-left: var(--space-2);
    font-size: 15px;
  }
  .card p {
    margin: 0 0 var(--space-2);
  }
  .games {
    padding: var(--space-2) var(--space-3);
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
  table {
    table-layout: fixed;
  }
  th {
    padding: 4px;
  }
  td {
    padding: 4px;
    white-space: nowrap;
  }
  .cut {
    overflow: hidden;
    text-overflow: ellipsis;
  }
</style>
