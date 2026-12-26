<script lang="ts">
  import { act } from '../../lib/act.ts';
  import { ask } from '../../lib/api.ts';
  import { confirmed } from '../../lib/confirmation.svelte.ts';
  import { Draft } from '../../lib/draft.svelte.ts';
  import { squaresOf } from '../../lib/qr-code.ts';
  import { session } from '../../lib/session.svelte.ts';
  import { t } from '../../lib/texts.svelte.ts';
  import Dialog from '../../parts/Dialog.svelte';
  import FormActions from '../../parts/FormActions.svelte';
  import QrCode from '../../parts/QrCode.svelte';
  import TextField from '../../parts/TextField.svelte';

  interface Props {
    onclose: () => void;
  }
  const { onclose }: Props = $props();

  interface Preparation {
    key: string;
    uri: string;
  }
  let preparation = $state.raw<Preparation>();
  const draft = new Draft({ code: '' });

  $effect(() => void prepare());

  async function prepare() {
    const isReady = await act(async () => {
      preparation = await confirmed(() =>
        ask<Preparation>('POST', '/api/me/totp', { type: 'setup' }),
      );
    });
    if (!isReady) onclose();
  }

  async function enable() {
    const request = { type: 'create', code: draft.now.code.replaceAll(' ', '') };
    await confirmed(() => ask('POST', '/api/me/totp', request));
    onclose();
    await session.refresh();
  }
</script>

{#if preparation}
  <Dialog
    title={t('account.twoFactor.enable.label')}
    description={t('account.twoFactor.enable.description')}
    {onclose}
  >
    <QrCode squares={squaresOf(preparation.uri)} label={t('panel.account.twoFactorImage')} />
    <TextField label={t('account.twoFactor.key')} value={preparation.key} readonly />
    <form onsubmit={(event) => event.preventDefault()}>
      <TextField
        label={t('auth.twoFactor.code')}
        hint={t('account.twoFactor.codeDescription')}
        problem={draft.problemOf('code')}
        inputmode="numeric"
        autocomplete="one-time-code"
        required
        bind:value={draft.now.code}
      />
      <FormActions
        answer={t('common.actions.continue')}
        action={() => act(() => draft.submit(enable), t('common.notifications.saved'))}
        {onclose}
      />
    </form>
  </Dialog>
{/if}
