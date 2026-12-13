<script lang="ts">
  import type { Snippet } from "svelte";
  import type { LibraryStatus } from "./api";

  /** `children`: the navigation tabs, shown next to the title. */
  let { status, children }: { status: LibraryStatus | null; children: Snippet } = $props();

  const state = $derived.by(() => {
    if (!status) return "Starting…";
    if (status.isImporting) return "Importing replays…";
    if (status.isWatching) return "Watching for new games";
    return "Not watching";
  });
</script>

<header>
  <div class="title">SC2 Helper</div>
  <nav>{@render children()}</nav>
  {#if status}
    <div class="state" class:active={status.isImporting || status.isWatching}>{state}</div>
    <div class="folders">
      {#if status.folders.length === 0}
        No replay folders found
      {:else}
        {#each status.folders as folder (folder.path)}
          <span title={folder.path}>{folder.toon}</span>
        {/each}
      {/if}
    </div>
    {#if status.failed > 0}
      <div class="warn">{status.failed} replay(s) could not be read</div>
    {/if}
    {#if status.lastError}
      <div class="error" title={status.lastError}>Error: {status.lastError}</div>
    {/if}
  {:else}
    <div class="state">{state}</div>
  {/if}
</header>

<style>
  header {
    display: flex;
    align-items: stretch;
    gap: 16px;
    padding: 0 16px;
    background: linear-gradient(180deg, rgba(20, 42, 78, 0.9), rgba(10, 22, 42, 0.9));
    border-bottom: 1px solid var(--border-strong);
    box-shadow: 0 1px 12px rgba(40, 110, 200, 0.18);
  }
  header > div {
    display: flex;
    align-items: center;
  }
  .title {
    font-weight: 700;
    font-size: 15px;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    padding-right: 16px;
    border-right: 1px solid var(--border);
  }
  nav {
    display: flex;
  }
  nav :global(button) {
    border: none;
    border-bottom: 2px solid transparent;
    border-radius: 0;
    background: none;
    color: var(--muted);
    padding: 14px 18px 12px;
    font-weight: 600;
    letter-spacing: 0.12em;
    text-transform: uppercase;
  }
  nav :global(button:focus-visible) {
    color: var(--text);
  }
  nav :global(button:hover) {
    color: var(--text);
  }
  nav :global(button.active) {
    color: var(--text);
    border-bottom-color: var(--accent);
    text-shadow: var(--accent-glow);
  }
  .state {
    color: var(--muted);
  }
  .state {
    margin-left: auto;
  }
  .state.active::before {
    content: "●";
    margin-right: 6px;
    color: var(--accent);
    text-shadow: var(--accent-glow);
  }
  .folders {
    display: flex;
    gap: 8px;
    color: var(--muted);
  }
  .warn {
    color: var(--warn);
  }
  .error {
    color: var(--loss);
    max-width: 30ch;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
