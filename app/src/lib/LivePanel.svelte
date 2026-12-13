<script lang="ts">
  import { onMount } from "svelte";
  import { liveState, onLiveChanged, type LiveView } from "./api";
  import { gameTime } from "./format";
  import BuildGuide from "./BuildGuide.svelte";

  let view = $state<LiveView | null>(null);

  const game = $derived(view?.state === "game" ? view : null);
  const clock = $derived(game && game.phase !== "loading" ? game.displayTime : null);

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
  {/if}

  <BuildGuide liveMatchup={game?.matchup ?? null} {clock} />
</main>

<style>
  main {
    padding: 16px;
  }
  .game {
    display: flex;
    align-items: center;
    gap: 24px;
  }
  .clock {
    font-size: 48px;
    font-variant-numeric: tabular-nums;
  }
  .phase {
    color: var(--muted);
  }
  .matchup {
    font-size: 22px;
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
  .muted {
    color: var(--muted);
  }
  .error {
    color: var(--loss);
  }
</style>
