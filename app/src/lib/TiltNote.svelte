<script lang="ts">
  /** A quiet suggestion after a losing streak; never spoken (the user's choice). */
  let { losses }: { losses: number } = $props();
</script>

<p class="tilt" role="note">
  <strong>{losses} losses in a row.</strong> A short break, a drink of water or a stretch often helps more than queuing
  again straight away.
</p>

<style>
  .tilt {
    margin: 0 0 var(--space-3);
    padding: var(--space-2) var(--space-3);
    border-left: 3px solid var(--warn);
    background: var(--panel);
  }
  .tilt strong {
    color: var(--warn);
    font-weight: 600;
  }
</style>
