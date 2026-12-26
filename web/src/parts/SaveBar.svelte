<script lang="ts">
  import { act } from '../lib/act.ts';
  import type { Draft } from '../lib/draft.svelte.ts';
  import { router } from '../lib/router.svelte.ts';
  import { t } from '../lib/texts.svelte.ts';
  import ActionButton from './ActionButton.svelte';

  /** Appears once something was changed, and reminds of it before leaving. */
  interface Props {
    draft: Draft<object>;
    save: () => Promise<unknown>;
  }
  const { draft, save }: Props = $props();

  $effect(() => router.watchUnsavedChanges(() => draft.isChanged));
</script>

{#if draft.isChanged}
  <div class="bar" role="region" aria-label={t('panel.unsaved.title')}>
    <span role="status">
      {draft.issues.length > 0 ? t('panel.unsaved.problems') : t('panel.unsaved.title')}
    </span>
    <button type="button" class="button quiet" onclick={() => draft.discard()}>
      {t('common.actions.revert')}
    </button>
    <ActionButton
      kind="main"
      action={() => act(() => draft.submit(save), t('common.notifications.saved'))}
    >
      {t('common.actions.save')}
    </ActionButton>
  </div>
{/if}

<style>
  .bar {
    position: fixed;
    inset: auto 0 18px;
    z-index: 3;
    display: flex;
    align-items: center;
    gap: 8px;
    width: min(560px, calc(100% - 28px));
    margin: 0 auto;
    padding: 8px 8px 8px 22px;
    border-radius: 12px;
    background: var(--text);
    color: var(--bg);
    box-shadow: 0 10px 30px #0005;
  }
  span {
    flex: 1;
  }
  .bar :global(.button.quiet) {
    color: var(--bg);
  }
  .bar :global(.button.quiet:hover:enabled) {
    background: #8884;
  }
  .bar :global(.button.main) {
    background: var(--bar-accent, var(--accent));
    border-color: var(--bar-accent, var(--accent));
    color: var(--on-bar-accent, var(--on-accent));
  }
  /* Tide's light accent has the colour of the bar. */
  :global([data-design='tide'][data-theme='light']) .bar {
    --bar-accent: #f6dda8;
    --on-bar-accent: #07303a;
  }
</style>
