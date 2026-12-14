<script lang="ts">
  import type { OpeningTag } from "./api";
  import { gameTime } from "./format";

  /** `showTimes` adds each tag's time, and lets keyboard focus open its evidence too (in tables of
   * clickable rows, tags stay out of the tab order and show it on hover only). */
  let { tags, showTimes = false }: { tags: OpeningTag[]; showTimes?: boolean } = $props();

  const id = $props.id();

  // In team games several opponents can share a tag; the earliest stands for them all.
  const shown = $derived(tags.filter((tag, index) => tags.findIndex((other) => other.name === tag.name) === index));
</script>

{#each shown as tag, index (tag.name)}
  {#if showTimes}
    <button type="button" class="chip has-popover evidence" aria-describedby="{id}-{index}">
      {tag.name}{" "}<span class="time">{gameTime(tag.seconds)}</span>
      <span class="popover" role="tooltip" id="{id}-{index}">{tag.detail}</span>
    </button>
  {:else}
    <span class="chip" title={tag.detail}>{tag.name}</span>
  {/if}
{/each}

<style>
  /* A button only to be focusable; it looks like the other chips. */
  .evidence {
    background: none;
    color: inherit;
    font: inherit;
    font-size: 12px;
    cursor: help;
  }
  .time {
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }
</style>
