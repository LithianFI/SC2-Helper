<script lang="ts">
  import { onMount } from "svelte";
  import { liveState, onLiveChanged, type LiveView } from "./api";
  import { endedAt, gameTime } from "./format";
  import BuildGuide from "./BuildGuide.svelte";

  let view = $state<LiveView | null>(null);


  const game = $derived(view?.state === "game" ? view : null);
  const clock = $derived(game && game.phase !== "loading" ? game.displayTime : null);
  /** The other player of a 1v1 the user is in. */
  const opponentName = $derived(
    game && game.me !== null && game.players.length === 2 ? game.players[1 - game.me].name : null,
  );

  const PHASE_LABELS = { loading: "Loading", playing: "In game", ended: "Game over" } as const;

  onMount(() => {
    const unlisten = onLiveChanged((next) => (view = next));
    liveState().then(
      (current) => (view = current),
      (error) => (view = { state: "error", message: String(error) }),
    );
    return () => {
      unlisten.then((stop) => stop());
    };
  });
</script>

<main>
  <div class="guide">
    <BuildGuide liveMatchup={game?.matchup ?? null} {clock} />
  </div>

  <aside>
    {#if !view}
      <p class="muted">Connecting…</p>
    {:else if view.state === "offline"}
      <p class="muted">StarCraft II is not running.</p>
    {:else if view.state === "menus"}
      <p class="muted">In the menus. Waiting for a game…</p>
    {:else if view.state === "error"}
      <p class="error">{view.message}</p>
    {:else}
      <div class="game">
        <div class="clock">{gameTime(view.displayTime)}</div>
        <div>
          <div class="phase">
            {PHASE_LABELS[view.phase]}{#if view.isReplay}&nbsp;· replay{/if}
          </div>
          <div class="matchup">{view.matchup ?? "Matchup unknown"}</div>
        </div>
      </div>
      <ul class="players">
        {#each view.players as player, index (index)}
          <li class:me={index === view.me}>
            {player.name} <span class="muted">{player.race}{player.isHuman ? "" : " (AI)"}</span>
          </li>
        {/each}
      </ul>
      {#if view.me === null}
        <p class="muted">Could not tell which player you are; your name isn't in your imported replays yet.</p>
      {/if}
      {#if opponentName !== null}
        {#if view.knownOpponents.length === 0}
          <p class="muted">First game against {opponentName}.</p>
        {:else}
          {#if view.knownOpponents.length > 1}
            <p class="warn">{view.knownOpponents.length} players named {opponentName} played before:</p>
          {/if}
          {#each view.knownOpponents as known (known.toon)}
            <section class="panel known">
              <div>
                <strong>{known.name}</strong>
                <span class="muted">
                  {known.games} {known.games === 1 ? "game" : "games"}, {known.wins}–{known.losses} · {known.races.join(", ")}
                  · last {endedAt(known.lastPlayedUnix)}
                </span>
              </div>
              {#if known.labels.length > 0}<div class="labels">{known.labels.join(", ")}</div>{/if}
              {#if known.commonTags.length > 0}
                <div>
                  <span class="muted">Usual openings:</span>
                  {known.commonTags.map((tag) => `${tag.name} ${tag.games}×`).join(", ")}
                </div>
              {/if}
              {#if known.note}<p class="note">{known.note}</p>{/if}
            </section>
          {/each}
        {/if}
      {/if}
    {/if}

  </aside>
</main>

<style>
  /* The build guide gets the room; game facts sit beside it. */
  main {
    padding: 12px 16px;
    display: grid;
    grid-template-columns: minmax(0, 1fr) 300px;
    gap: 16px;
    align-items: start;
  }
  aside {
    position: sticky;
    top: 12px;
    margin-top: 16px;
    max-height: calc(100vh - 24px);
    overflow-y: auto;
  }
  .game {
    display: flex;
    align-items: center;
    gap: 16px;
  }
  .clock {
    font-size: 36px;
    font-variant-numeric: tabular-nums;
  }
  .phase {
    color: var(--muted);
  }
  .matchup {
    font-size: 20px;
  }
  .players {
    list-style: none;
    padding: 0;
    margin: 16px 0;
  }
  .players li {
    padding: 2px 0;
  }
  .me {
    color: var(--accent);
  }
  .known {
    padding: 8px 12px;
    margin-bottom: 12px;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .labels {
    color: var(--warn);
  }
  .note {
    margin: 0;
    white-space: pre-wrap;
  }
</style>
