<script lang="ts">
  import type { Failure } from "./errors";

  /** Shows a failure: the summary first, the technical detail small after it. */
  let { failure }: { failure: Failure } = $props();
</script>

<p class="note" role="alert">
  <span class="error">{failure.summary}</span>
  <span class="muted detail">{failure.detail}</span>
</p>

<style>
  .note {
    margin: 0 0 var(--space-2);
  }
  .detail {
    font-size: 12px;
    overflow-wrap: anywhere;
  }
</style>
