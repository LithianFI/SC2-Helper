<script module lang="ts">
  import type { TurnSummary } from "./turningPoint";

  /** By game id: the card comes back after every game, and a replay needn't be read twice. */
  const summaries = new Map<number, TurnSummary | null>();
</script>

<script lang="ts">
  import { gameDetail } from "./api";
  import ErrorNote from "./ErrorNote.svelte";
  import { describeFailure, type Failure } from "./errors";
  import { endedAt, gameTime } from "./format";
  import { RECAP_MIN_GAMES, RECAP_WINDOW, type Recap } from "./recap";
  import TagChips from "./TagChips.svelte";
  import { turnSummary } from "./turningPoint";

  /** A quick look at the latest played game: what decided it, and its figures against the player's
   * own recent games. */
  let { recap, onOpen }: { recap: Recap; onOpen: (id: number) => void } = $props();

  const game = $derived(recap.game);
  const opponentTags = $derived(game.tags.filter((tag) => !tag.isOwn));
  const hasAverages = $derived(recap.figures.some((figure) => figure.average !== null));

  let turn = $state<TurnSummary | null>(null);
  let turnError = $state<Failure | null>(null);

  // The turning point needs the replay read again (the game page does the same); only between games,
  // as the card only shows then.
  $effect(() => {
    const id = game.id;
    turnError = null;
    if (summaries.has(id)) {
      turn = summaries.get(id) ?? null;
      return;
    }
    turn = null;
    gameDetail({ stored: id }).then(
      (detail) => {
        const summary = turnSummary(detail);
        summaries.set(id, summary);
        if (game.id === id) turn = summary;
      },
      (error) => {
        if (game.id === id) turnError = describeFailure("Could not read the replay for what decided the game.", error);
      },
    );
  });
</script>

<section class="panel card" aria-label="Latest game">
  <div class="head">
    <h3 class="heading">Latest game</h3>
    <button onclick={() => onOpen(game.id)}>Open game</button>
  </div>
  <p class="title">
    <strong>{game.map} · {game.matchup ?? "–"}</strong>
    <span class={game.result?.toLowerCase()}>{game.result ?? "–"}</span>
    <span class="muted">{endedAt(game.endedAtUnix)} · {gameTime(game.durationSeconds)}</span>
    {#if opponentTags.length > 0}<span><span class="muted">Opponent:</span> <TagChips tags={opponentTags} /></span>{/if}
  </p>

  {#if turn}
    <p class="decided">
      <span class="label">Decided</span>
      <strong class={turn.isWin ? "better" : "worse"}>{turn.headline}</strong>{turn.reason ? `: ${turn.reason}` : ""}
      <span class="small muted" title="Lead in resources invested (spent on what is still alive), you minus your opponent"
        >({turn.lead})</span
      >
    </p>
  {/if}
  {#if turnError}<ErrorNote failure={turnError} />{/if}

  <div class="figures">
    {#each recap.figures as figure (figure.label)}
      <div class="figure">
        <span class="label">{figure.label}</span>
        <strong>{figure.value}</strong>
        {#if figure.average !== null}
          <span class="small"><span class={figure.verdict}>{figure.delta}</span> <span class="muted">vs {figure.average}</span></span>
        {/if}
      </div>
    {/each}
  </div>

  <p class="summary small muted">
    {#if hasAverages}
      Compared with your average over your previous {Math.min(recap.earlierCount, RECAP_WINDOW)} {game.matchup} games
      {#if recap.best}{" · "}Went well: <span class="better">{recap.best.label}</span>{/if}
      {#if recap.worst}
        {" · "}Cost you: <span class="worse">{recap.worst.label}</span>
        {#if recap.worst.isPastPros}<span class="worse" title="Worse than three in four pro games in the matchup">{" "}⚠</span>{/if}
      {/if}
    {:else}
      Fewer than {RECAP_MIN_GAMES} earlier {game.matchup} games to compare with.
    {/if}
  </p>
</section>

<style>
  .card {
    padding: var(--space-3) var(--space-4);
    margin-bottom: var(--space-3);
  }
  .head {
    display: flex;
    justify-content: space-between;
    align-items: center;
  }
  .head .heading {
    margin: 0;
  }
  .title {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: var(--space-1) var(--space-3);
    margin: var(--space-1) 0 var(--space-3);
  }
  .decided {
    margin: 0 0 var(--space-3);
  }
  .decided .label {
    margin-right: var(--space-2);
  }
  .figures {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(120px, 1fr));
    gap: var(--space-3) var(--space-4);
  }
  .figure {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .label {
    color: var(--muted);
    white-space: nowrap;
  }
  .figure strong {
    font-size: 18px;
    font-weight: 500;
    font-variant-numeric: tabular-nums;
  }
  .small {
    font-size: 12px;
  }
  .summary {
    margin: var(--space-3) 0 0;
  }
  .better {
    color: var(--win);
  }
  .worse {
    color: var(--loss);
  }
</style>
