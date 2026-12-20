<script lang="ts">
  // The page of the in-game overlay window: the next steps of the build being played, at a glance.
  import { onMount } from "svelte";
  import {
    generalReminders,
    listBuilds,
    liveBuildOptions,
    liveState,
    onLiveChanged,
    onOverlayShown,
    type BuildsView,
    type LiveView,
    type Reminder,
  } from "./api";
  import { SOON_SECONDS, chooseBuild, currentStepIndex, upcomingReminder } from "./buildProgress";
  import { describeFailure, type Failure } from "./errors";
  import { gameTime, stepWhen } from "./format";

  let live = $state<LiveView | null>(null);
  let builds = $state<BuildsView | null>(null);
  /** The Live tab's map, for the preview; in a game the cues' build is shown. */
  let previewMap = $state<string | null>(null);
  let general = $state<Reminder[]>([]);
  let loadFailure = $state<Failure | null>(null);
  /** Set while previewing outside a game: the matchup the Live tab shows. */
  let previewMatchup = $state<string | null>(null);

  const game = $derived(live?.state === "game" ? live : null);
  const isPreview = $derived(!game);
  const matchup = $derived(game ? game.matchup : previewMatchup);
  /** A preview shows the build from its start. */
  const clock = $derived(game ? (game.phase === "loading" ? 0 : game.displayTime) : 0);
  const build = $derived(chooseBuild(builds, matchup, previewMap, { liveId: game?.buildId }));
  const currentIndex = $derived(currentStepIndex(build, clock));
  const nextStep = $derived(build?.steps[currentIndex + 1] ?? null);
  const stepAfterNext = $derived(build?.steps[currentIndex + 2] ?? null);
  const reminder = $derived(upcomingReminder([...(build?.reminders ?? []), ...general], clock));

  /** Builds can change between games, so they are read again each time the overlay appears. */
  async function loadBuilds() {
    try {
      let options;
      [builds, general, options] = await Promise.all([listBuilds(), generalReminders(), liveBuildOptions()]);
      previewMap = options.map;
      loadFailure = null;
    } catch (error) {
      loadFailure = describeFailure("Could not read the builds.", error);
    }
  }

  onMount(() => {
    const unlistenLive = onLiveChanged((next) => (live = next));
    const unlistenShown = onOverlayShown((matchupToPreview) => {
      previewMatchup = matchupToPreview;
      loadBuilds();
    });
    liveState().then(
      (current) => (live = current),
      () => (live = null),
    );
    loadBuilds();
    return () => {
      unlistenLive.then((stop) => stop());
      unlistenShown.then((stop) => stop());
    };
  });
</script>

<div class="overlay-panel">
  <div class="top">
    <span class="clock">{gameTime(clock)}</span>
    <span class="name">{build?.name ?? matchup ?? ""}</span>
    {#if isPreview}<span class="chip">Preview</span>{/if}
  </div>
  {#if loadFailure}
    <p class="warn">{loadFailure.summary}</p>
  {:else if !build}
    <p class="muted">No build for {matchup ?? "this game"}.</p>
  {:else if nextStep}
    <div class="next" class:soon={nextStep.atSeconds - clock <= SOON_SECONDS}>{nextStep.text}</div>
    <div class="when">
      <span class="in">in {Math.max(0, Math.ceil(nextStep.atSeconds - clock))}s</span>
      <span class="muted">at {stepWhen(nextStep.atSeconds, nextStep.supply)}</span>
    </div>
    {#if stepAfterNext}
      <div class="then muted">Then {stepAfterNext.text} at {stepWhen(stepAfterNext.atSeconds, stepAfterNext.supply)}</div>
    {/if}
  {:else}
    <div class="next">Build order done</div>
  {/if}
  {#if reminder}
    {@const seconds = Math.ceil(reminder.atSeconds - clock)}
    <div class="reminder">
      <span class="chip">Reminder</span>
      <span class="reminder-text">{reminder.reminder.text}</span>
      <span class="muted">{seconds <= 0 ? "now" : `in ${seconds}s`}</span>
    </div>
  {/if}
</div>

<style>
  /* Fills the fixed-size window, so it sits flush in whichever corner the window is in. */
  .overlay-panel {
    box-sizing: border-box;
    height: 100vh;
    padding: var(--space-3) var(--space-4);
    background: var(--overlay-bg);
    border: 1px solid var(--border);
    border-left: 3px solid var(--accent);
    border-radius: 4px;
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    overflow: hidden;
  }
  .top {
    display: flex;
    align-items: baseline;
    gap: var(--space-2);
    min-width: 0;
  }
  .clock {
    font-size: 20px;
    font-variant-numeric: tabular-nums;
  }
  .name {
    flex: 1;
    min-width: 0;
    color: var(--muted);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .next {
    font-size: 26px;
    font-weight: 600;
    line-height: 1.2;
    /* Two lines at most; a longer step is cut rather than pushing the rest out. */
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
  .next.soon {
    color: var(--warn);
  }
  .in {
    font-size: 20px;
    font-variant-numeric: tabular-nums;
    margin-right: var(--space-2);
  }
  .then,
  .reminder-text {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .reminder {
    margin-top: auto;
    display: flex;
    align-items: baseline;
    gap: var(--space-2);
    min-width: 0;
    font-size: 18px;
  }
  .reminder .chip {
    font-size: 12px;
    border-color: var(--accent);
    flex-shrink: 0;
  }
  .reminder-text {
    min-width: 0;
  }
  p {
    margin: 0;
  }
</style>
