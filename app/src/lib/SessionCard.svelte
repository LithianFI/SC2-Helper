<script lang="ts">
  import { endedAt, playTime, timeOfDay } from "./format";
  import type { Session } from "./session";
  import TiltNote from "./TiltNote.svelte";

  /** The latest run of games played close together, against the player's own earlier games. */
  let { session }: { session: Session } = $props();

  /** Oldest first, so the strip reads left to right like the evening went. */
  const results = $derived([...session.games].reverse());
  const hasUsual = $derived(session.figures.some((figure) => figure.usual !== null));
  const streakText = $derived.by(() => {
    const streak = session.streak;
    // The break note already says it.
    if (!streak || streak.count < 2 || session.shouldSuggestBreak) return null;
    return `${streak.count} ${streak.result === "Win" ? "wins" : "losses"} in a row`;
  });

  function letter(result: string | null): string {
    if (result === "Win") return "W";
    if (result === "Loss") return "L";
    return "–";
  }
</script>

<section class="panel card" aria-label="Session">
  <div class="head">
    <h3 class="heading">{session.isOngoing ? "This session" : "Last session"}</h3>
    <span class="muted small">{endedAt(session.startUnix)}–{timeOfDay(session.endUnix)}</span>
  </div>
  <p class="title">
    <strong>{session.games.length} games</strong>
    <span><span class="win">{session.wins}</span>–<span class="loss">{session.losses}</span></span>
    <span class="muted">{playTime(session.playedSeconds)} played</span>
    <span class="strip" aria-label="Results, oldest first">
      {#each results as game (game.id)}
        <span class="result {game.result?.toLowerCase()}" title="{game.matchup ?? ''} {game.map}">{letter(game.result)}</span>
      {/each}
    </span>
    {#if streakText}<span class={session.streak?.result === "Win" ? "win" : "loss"}>{streakText}</span>{/if}
  </p>

  {#if session.shouldSuggestBreak && session.streak}<TiltNote losses={session.streak.count} />{/if}

  <div class="figures">
    {#each session.figures as figure (figure.label)}
      <div class="figure">
        <span class="label">{figure.label}</span>
        <strong>{figure.value}</strong>
        {#if figure.usual !== null}
          <span class="small"><span class={figure.verdict}>{figure.delta}</span> <span class="muted">vs {figure.usual}</span></span>
        {/if}
      </div>
    {/each}
  </div>
  <p class="summary small muted">
    {#if hasUsual}
      Session averages against your previous {session.baselineCount} games, all matchups.
    {:else}
      Session averages; too few earlier games to compare with.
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
    align-items: baseline;
  }
  .head .heading {
    margin: 0;
  }
  .title {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-1) var(--space-3);
    margin: var(--space-1) 0 var(--space-3);
  }
  .strip {
    display: inline-flex;
    gap: 2px;
  }
  .result {
    width: 18px;
    height: 18px;
    display: inline-grid;
    place-items: center;
    font-size: 11px;
    font-weight: 600;
    border-radius: var(--radius);
    border: 1px solid var(--border);
    color: var(--muted);
  }
  .result.win {
    color: var(--win);
    border-color: var(--win);
  }
  .result.loss {
    color: var(--loss);
    border-color: var(--loss);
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
