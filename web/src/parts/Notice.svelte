<script lang="ts">
  import type { Snippet } from 'svelte';

  interface Props {
    title?: string;
    children?: Snippet;
    action?: Snippet;
    isUrgent?: boolean;
  }
  const { title, children, action, isUrgent = false }: Props = $props();
</script>

<div class="notice" role={isUrgent ? 'alert' : 'status'}>
  <p>
    {#if title}<strong>{title}</strong>{/if}
    {@render children?.()}
  </p>
  {@render action?.()}
</div>

<style>
  .notice {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 10px 16px;
    padding: 14px 16px;
    border-radius: var(--corner);
    background: var(--note);
    color: var(--on-note);
  }
  p {
    flex: 1 1 280px;
    max-width: 68ch;
    overflow-wrap: anywhere;
  }
  .notice :global(.button) {
    border-color: currentColor;
    color: inherit;
  }
  .notice :global(.button:hover) {
    background: #0002;
  }
</style>
