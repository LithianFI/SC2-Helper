<script lang="ts">
  import { onMount } from "svelte";
  import { liveAlign, liveState, onLiveChanged, setLiveAlign, type LiveAlign, type LiveView } from "./api";
  import { endedAt, gameTime } from "./format";
  import BuildGuide from "./BuildGuide.svelte";
  import ErrorNote from "./ErrorNote.svelte";
  import OverlayControls from "./OverlayControls.svelte";
  import { describeFailure, type Failure } from "./errors";
  import type { Session } from "./session";
  import TiltNote from "./TiltNote.svelte";
  import LatestGameCard from "./LatestGameCard.svelte";
  import type { Recap } from "./recap";

  /** The latest session, for its record and a break suggestion between games; `recap`, the game just
   * played, shown between games. `playedMaps`: maps of own games, newest first, to choose the map from. */
  let {
    session,
    recap,
    onOpenGame,
    playedMaps,
  }: {
    session: Session | null;
    recap: Recap | null;
    onOpenGame: (id: number) => void;
    playedMaps: string[];
  } = $props();

  let view = $state<LiveView | null>(null);
  let align = $state<LiveAlign>("left");
  let alignError = $state<Failure | null>(null);
  /** The matchup the guide shows, for the overlay's preview. */
  let guideMatchup = $state<string | null>(null);

  function changeAlign(next: LiveAlign) {
    align = next;
    setLiveAlign(next).then(() => (alignError = null), (error) => (alignError = describeFailure("Could not save the layout.", error)));
  }

  const game = $derived(view?.state === "game" ? view : null);
  const clock = $derived(game && game.phase !== "loading" ? game.displayTime : null);
  /** The other player of a 1v1 the user is in. */
  const opponentName = $derived(
    game && game.me !== null && game.players.length === 2 ? game.players[1 - game.me].name : null,
  );

  /** Not while loading or playing: the note is for deciding whether to queue again. */
  const isBetweenGames = $derived(!game || game.phase === "ended");
  const ongoingSession = $derived(session?.isOngoing ? session : null);

  const PHASE_LABELS = { loading: "Loading", playing: "In game", ended: "Game over" } as const;

  onMount(() => {
    const unlisten = onLiveChanged((next) => (view = next));
    liveAlign().then(
      (saved) => (align = saved),
      (error) => (alignError = describeFailure("Could not load the layout setting.", error)),
    );
    liveState().then(
      (current) => (view = current),
      (error) => (view = { state: "error", message: String(error) }),
    );
    return () => {
      unlisten.then((stop) => stop());
    };
  });
</script>

<main class:right={align === "right"}>
  <div class="guide">
    {#if alignError}<ErrorNote failure={alignError} />{/if}
    {#if recap && isBetweenGames}<LatestGameCard {recap} onOpen={onOpenGame} />{/if}
    <BuildGuide
      liveMatchup={game?.matchup ?? null}
      {clock}
      liveBuild={game ? { id: game.buildId, isDrawn: game.isDrawnBuild } : null}
      {playedMaps}
      {align}
      onAlignChange={changeAlign}
      bind:shownMatchup={guideMatchup}
      lastMatchup={recap?.game.matchup ?? null}
    />
  </div>

  <!-- Without a game the overlay card comes first, level with the guide column's top; status lines
       go below it so their changing text doesn't shift it. -->
  <aside>
    {#if view?.state === "game"}
      <div>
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
                    {#if known.mmr !== null}· MMR {known.mmr}{/if}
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
      </div>
    {/if}
    <OverlayControls matchup={guideMatchup} />
    <div class="status">
      {#if !view}
        <p class="muted">Connecting…</p>
      {:else if view.state === "offline"}
        <p class="muted">StarCraft II is not running.</p>
      {:else if view.state === "menus"}
        <p class="muted">In the menus. Waiting for a game…</p>
      {:else if view.state === "error"}
        <ErrorNote failure={{ summary: "Could not read the game's state.", detail: view.message }} />
      {/if}
      {#if ongoingSession && isBetweenGames}
        <p class="session">
          <span class="muted">This session:</span>
          {ongoingSession.games.length} games, <span class="win">{ongoingSession.wins}</span>–<span class="loss"
            >{ongoingSession.losses}</span
          >
        </p>
        {#if ongoingSession.shouldSuggestBreak && ongoingSession.streak}
          <TiltNote losses={ongoingSession.streak.count} />
        {/if}
      {/if}
    </div>
  </aside>
</main>

<style>
  /* The build guide gets the room; game facts sit beside it. */
  main {
    padding: var(--space-3) var(--space-4);
    display: grid;
    grid-template-columns: minmax(0, 1fr) 300px;
    gap: var(--space-4);
    align-items: start;
  }
  /* The guide on the right, nearer a main screen to the right of this one. */
  main.right {
    grid-template-columns: 300px minmax(0, 1fr);
  }
  main.right .guide {
    order: 2;
  }
  aside {
    position: sticky;
    top: calc(var(--header-height) + var(--space-3));
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
    max-height: calc(100vh - var(--header-height) - 2 * var(--space-3));
    overflow-y: auto;
  }
  .game {
    display: flex;
    align-items: center;
    gap: var(--space-4);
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
    margin: var(--space-4) 0;
  }
  .players li {
    padding: 2px 0;
  }
  .me {
    color: var(--accent);
  }
  .known {
    padding: var(--space-2) var(--space-3);
    margin-bottom: var(--space-3);
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
  }
  .labels {
    color: var(--warn);
  }
  .status p {
    margin: 0 0 var(--space-2);
  }
  .note {
    margin: 0;
    white-space: pre-wrap;
  }
</style>
