<script lang="ts" generics="T">
  import type { Snippet } from 'svelte';
  import { explanationOf } from '../lib/act.ts';
  import { isEndOfSession, session } from '../lib/session.svelte.ts';
  import { t } from '../lib/texts.svelte.ts';
  import Notice from './Notice.svelte';

  /**
   * Shows something once it has arrived, or why it did not. What was there
   * before stays until then.
   */
  interface Props {
    load: () => Promise<T>;
    children: Snippet<[T]>;
  }
  const { load, children }: Props = $props();

  let attempt = $state(0);
  let isWaiting = $state(true);
  let outcome = $state.raw<{ loaded: T } | { error: unknown }>();

  $effect(() => {
    void attempt;
    let isWanted = true;
    isWaiting = true;
    const settle = (news: { loaded: T } | { error: unknown }) => {
      if (!isWanted) return;
      outcome = news;
      isWaiting = false;
    };
    load().then(
      (loaded) => settle({ loaded }),
      (error: unknown) => {
        session.hasEnded(error);
        settle({ error });
      },
    );
    return () => (isWanted = false);
  });
</script>

{#if !outcome}
  <p class="pending" role="status">{t('common.loading')}</p>
{:else if 'loaded' in outcome}
  <!-- Nobody should change what is about to go. -->
  <div inert={isWaiting}>{@render children(outcome.loaded)}</div>
{:else}
  {@const { error } = outcome}
  {#if !isEndOfSession(error)}
    <Notice isUrgent>
      {explanationOf(error)}
      {#snippet action()}
        <button type="button" class="button" onclick={() => (attempt += 1)}>
          {t('common.actions.retry')}
        </button>
      {/snippet}
    </Notice>
  {/if}
{/if}

<style>
  div {
    display: contents;
  }
</style>
