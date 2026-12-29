<script lang="ts">
  let { text, error = false }: { text: string; error?: boolean } = $props();
</script>

<div class={["message selectable", { error }]}>{text}</div>

<style>
  .message {
    display: grid;
    place-items: center;
    height: 100%;
    padding: 32px;
    color: var(--faint);
    text-align: center;
  }

  .error {
    color: var(--red);
  }
</style>
