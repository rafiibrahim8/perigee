<script lang="ts">
  import type { Snippet } from 'svelte';

  interface Props {
    kind?: 'main' | 'quiet' | 'risky' | 'destructive';
    label?: string;
    disabled?: boolean;
    action: () => Promise<unknown> | void;
    children: Snippet;
  }
  const { kind, label, disabled = false, action, children }: Props = $props();

  let isBusy = $state(false);

  async function run() {
    isBusy = true;
    try {
      await action();
    } finally {
      isBusy = false;
    }
  }
</script>

<button
  type="button"
  class={['button', kind]}
  aria-label={label}
  aria-busy={isBusy}
  disabled={disabled || isBusy}
  onclick={run}
>
  {@render children()}
</button>
