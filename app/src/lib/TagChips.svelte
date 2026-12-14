<script lang="ts">
  import type { OpeningTag } from "./api";
  import { gameTime } from "./format";

  /** `showTimes` adds each tag's time; hovering always shows its evidence. */
  let { tags, showTimes = false }: { tags: OpeningTag[]; showTimes?: boolean } = $props();

  // In team games several opponents can share a tag; the earliest stands for them all.
  const shown = $derived(tags.filter((tag, index) => tags.findIndex((other) => other.name === tag.name) === index));
</script>

{#each shown as tag (tag.name)}
  <span class="chip" title={tag.detail}>
    {tag.name}{#if showTimes}{" "}<span class="time">{gameTime(tag.seconds)}</span>{/if}
  </span>
{/each}

<style>
  .time {
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }
</style>
