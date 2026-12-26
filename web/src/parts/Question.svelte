<script lang="ts">
  import { act } from '../lib/act.ts';
  import { t } from '../lib/texts.svelte.ts';
  import ActionButton from './ActionButton.svelte';
  import Dialog from './Dialog.svelte';

  /** Asks before something that cannot be taken back or that others notice. */
  interface Props {
    title: string;
    description: string;
    answer: string;
    success?: string;
    isDestructive?: boolean;
    action: () => Promise<unknown>;
    onclose: () => void;
  }
  const {
    title,
    description,
    answer,
    success,
    isDestructive = false,
    action,
    onclose,
  }: Props = $props();

  const confirm = async () => {
    if (await act(action, success)) onclose();
  };
</script>

<Dialog {title} {description} {onclose}>
  <div class="actions">
    <button type="button" class="button" onclick={onclose}>{t('common.actions.cancel')}</button>
    <ActionButton kind={isDestructive ? 'destructive' : 'main'} action={confirm}>
      {answer}
    </ActionButton>
  </div>
</Dialog>
