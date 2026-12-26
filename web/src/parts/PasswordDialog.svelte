<script lang="ts">
  import { act } from '../lib/act.ts';
  import { confirmation } from '../lib/confirmation.svelte.ts';
  import { t } from '../lib/texts.svelte.ts';
  import Dialog from './Dialog.svelte';
  import FormActions from './FormActions.svelte';
  import TextField from './TextField.svelte';

  let password = $state('');
</script>

<Dialog
  title={t('panel.confirm.title')}
  description={t('panel.confirm.explanation')}
  onclose={() => confirmation.cancel()}
>
  <form onsubmit={(event) => event.preventDefault()}>
    <TextField
      label={t('account.password.current')}
      type="password"
      autocomplete="current-password"
      required
      bind:value={password}
    />
    <FormActions
      answer={t('common.actions.continue')}
      action={() => act(() => confirmation.confirm(password))}
      onclose={() => confirmation.cancel()}
    />
  </form>
</Dialog>
