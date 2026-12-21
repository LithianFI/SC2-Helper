<script lang="ts">
  import type { Snippet } from "svelte";
  import type { LibraryStatus } from "./api";

  /** `sections`: the main navigation, next to the title; `end`: navigation set apart at the far right. */
  let { status, sections, end }: { status: LibraryStatus | null; sections: Snippet; end: Snippet } = $props();

  const statusText = $derived.by(() => {
    if (!status) return "Starting…";
    if (status.isImporting) {
      if (status.importTotal === 0) return "Importing replays…";
      return `Importing replays… ${status.importDone.toLocaleString()} / ${status.importTotal.toLocaleString()}`;
    }
    if (status.isTraining) {
      return `Recalibrating the win model… ${status.trainingDone.toLocaleString()} / ${status.trainingTotal.toLocaleString()}`;
    }
    if (status.isWatching) return "Watching for new games";
    return "Not watching";
  });

  let height = $state(0);
  // Sticky parts of each page sit below the header, which can change height with the font.
  $effect(() => {
    document.documentElement.style.setProperty("--header-height", `${height}px`);
  });
</script>

<header bind:offsetHeight={height}>
  <div class="title">SC2 Helper</div>
  <nav aria-label="Sections">{@render sections()}</nav>
  {#if status}
    <div class="item state" class:active={status.isImporting || status.isTraining || status.isWatching} title={statusText}>{statusText}</div>
    <div class="item folders">
      {#if status.folders.length === 0}
        No replay folders found
      {:else}
        {#each status.folders as folder (folder.path)}
          <span title={folder.path}>{folder.toon}</span>
        {/each}
      {/if}
    </div>
    {#if status.failed > 0}
      <div class="item warn" title="{status.failed} replay(s) could not be read">{status.failed} unreadable</div>
    {/if}
    {#if status.lastError}
      <!-- Not an .item: its overflow clipping would cut off the popover. -->
      <span class="problem has-popover">
        <button type="button" class="error" aria-describedby="import-problem">⚠&#xFE0E; Import problem</button>
        <span class="popover end" role="tooltip" id="import-problem">{status.lastError}</span>
      </span>
    {/if}
  {:else}
    <div class="item state">{statusText}</div>
  {/if}
  <nav class="end" aria-label="App">{@render end()}</nav>
</header>

<style>
  /* Stays in view while the page scrolls; above content such as charts and popovers. */
  header {
    position: sticky;
    top: 0;
    z-index: 10;
    display: flex;
    align-items: stretch;
    gap: var(--space-4);
    padding: 0 var(--space-4);
    background: var(--header-bg);
    border-bottom: 1px solid var(--border-strong);
    box-shadow: var(--header-shadow);
  }
  .title {
    flex: none;
    display: flex;
    align-items: center;
    font-weight: 700;
    font-size: 15px;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    padding-right: var(--space-4);
    border-right: 1px solid var(--border);
    white-space: nowrap;
  }
  nav {
    display: flex;
    flex: none;
  }
  nav.end {
    padding-left: 8px;
    border-left: 1px solid var(--border);
  }
  /* The title and tabs keep their size; these shrink with an ellipsis instead of
     pushing anything out of the window. */
  .item {
    align-self: center;
    min-width: 0;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  nav :global(button) {
    border: none;
    border-bottom: 2px solid transparent;
    border-radius: 0;
    background: none;
    color: var(--muted);
    padding: 14px 14px 12px;
    font-weight: 600;
    letter-spacing: 0.12em;
    text-transform: uppercase;
  }
  nav :global(button:focus-visible) {
    color: var(--text);
    outline-offset: -2px;
  }
  /* Tabs keep their underline, not the control border, on hover. */
  nav :global(button:hover:not(:disabled)) {
    color: var(--text);
    border-bottom-color: transparent;
  }
  nav :global(button.active),
  nav :global(button.active:hover:not(:disabled)) {
    color: var(--text);
    border-bottom-color: var(--accent);
    text-shadow: var(--accent-glow);
  }
  .state {
    color: var(--muted);
    margin-left: auto;
  }
  .state.active::before {
    content: "●";
    margin-right: var(--space-2);
    color: var(--accent);
    text-shadow: var(--accent-glow);
  }
  .folders {
    color: var(--muted);
    /* The account id matters least, so it gives way first. */
    flex-shrink: 4;
  }
  .folders span + span {
    margin-left: var(--space-2);
  }
  .warn {
    color: var(--warn);
    flex-shrink: 0;
  }
  .problem {
    align-self: center;
    flex-shrink: 0;
  }
  .problem button {
    border-color: var(--loss);
    background: none;
    white-space: nowrap;
  }
</style>
