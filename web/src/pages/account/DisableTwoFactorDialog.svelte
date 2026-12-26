<script lang="ts">
  import { act } from '../../lib/act.ts';
  import { ask } from '../../lib/api.ts';
  import { Draft } from '../../lib/draft.svelte.ts';
  import { session } from '../../lib/session.svelte.ts';
  import { t } from '../../lib/texts.svelte.ts';
  import Dialog from '../../parts/Dialog.svelte';
  import FormActions from '../../parts/FormActions.svelte';
  import TextField from '../../parts/TextField.svelte';

  interface Props {
    onclose: () => void;
  }
  const { onclose }: Props = $props();

  const draft = new Draft({ currentPassword: '' });

  async function disable() {
    await ask('POST', '/api/me/totp', { type: 'delete', ...$state.snapshot(draft.now) });
    onclose();
    await session.refresh();
  }
</script>

<Dialog
  title={t('account.twoFactor.disable.label')}
  description={t('account.twoFactor.disable.description')}
  {onclose}
>
  <form onsubmit={(event) => event.preventDefault()}>
    <TextField
      label={t('account.password.current')}
      problem={draft.problemOf('currentPassword')}
      type="password"
      autocomplete="current-password"
      required
      bind:value={draft.now.currentPassword}
    />
    <FormActions
      answer={t('account.twoFactor.disable.label')}
      action={() => act(() => draft.submit(disable), t('common.notifications.saved'))}
      {onclose}
    />
  </form>
</Dialog>
