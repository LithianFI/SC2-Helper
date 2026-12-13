<script lang="ts">
  import type { LibraryStatus } from "./api";

  let { status }: { status: LibraryStatus | null } = $props();

  const state = $derived.by(() => {
    if (!status) return "Starting…";
    if (status.isImporting) return "Importing replays…";
    if (status.isWatching) return "Watching for new games";
    return "Not watching";
  });
</script>

<header>
  <div class="title">SC2 Helper</div>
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
    align-items: center;
    gap: 16px;
    padding: 10px 16px;
    background: var(--panel);
    border-bottom: 1px solid var(--border);
  }
  .title {
    font-weight: 600;
    font-size: 16px;
  }
  .state {
    color: var(--muted);
  }
  .state.active::before {
    content: "● ";
    color: var(--accent);
  }
  .folders {
    display: flex;
    gap: 8px;
    color: var(--muted);
    margin-left: auto;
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
