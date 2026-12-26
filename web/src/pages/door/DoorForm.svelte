<script lang="ts">
  import type { Snippet } from 'svelte';
  import { explanationOf } from '../../lib/act.ts';
  import { Cancelled } from '../../lib/confirmation.svelte.ts';
  import { session } from '../../lib/session.svelte.ts';
  import Notice from '../../parts/Notice.svelte';

  /** Explains problems right here, because the next try begins here too. */
  interface Props {
    answer: string;
    /** Someone whose session ended has to sign in again first. */
    needsSession?: boolean;
    action: () => Promise<unknown>;
    children: Snippet;
  }
  const { answer, needsSession = false, action, children }: Props = $props();

  let isBusy = $state(false);
  let problem = $state<string>();

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    if (isBusy) return;
    isBusy = true;
    problem = undefined;
    try {
      await action();
    } catch (error) {
      const isExplained = error instanceof Cancelled || (needsSession && session.hasEnded(error));
      if (!isExplained) problem = explanationOf(error);
    } finally {
      isBusy = false;
    }
  }
</script>

<form onsubmit={submit}>
  {#if problem}<Notice isUrgent>{problem}</Notice>{/if}
  {@render children()}
  <button class="button main" disabled={isBusy} aria-busy={isBusy}>{answer}</button>
</form>
