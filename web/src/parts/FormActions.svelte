<script lang="ts">
  import { t } from '../lib/texts.svelte.ts';

  /** Belongs into a form, so Enter works too. */
  interface Props {
    answer: string;
    action: () => Promise<unknown>;
    onclose: () => void;
  }
  const { answer, action, onclose }: Props = $props();

  let isBusy = $state(false);

  async function submit(event: MouseEvent) {
    const form = (event.currentTarget as HTMLButtonElement).form;
    if (!form?.reportValidity()) return;
    isBusy = true;
    try {
      await action();
    } finally {
      isBusy = false;
    }
  }
</script>

<div class="actions">
  <button type="button" class="button" onclick={onclose}>{t('common.actions.cancel')}</button>
  <button class="button main" disabled={isBusy} aria-busy={isBusy} onclick={submit}>
    {answer}
  </button>
</div>
