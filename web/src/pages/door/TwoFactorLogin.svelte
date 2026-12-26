<script lang="ts">
  import { act } from '../../lib/act.ts';
  import { ask, read } from '../../lib/api.ts';
  import { Cancelled } from '../../lib/confirmation.svelte.ts';
  import { Draft } from '../../lib/draft.svelte.ts';
  import { messages } from '../../lib/messages.svelte.ts';
  import { router } from '../../lib/router.svelte.ts';
  import { t } from '../../lib/texts.svelte.ts';
  import ActionButton from '../../parts/ActionButton.svelte';
  import TextField from '../../parts/TextField.svelte';
  import Door from './Door.svelte';
  import DoorForm from './DoorForm.svelte';

  const draft = new Draft({ totpCode: '' });
  let isWrong = $state(false);

  $effect(() => {
    // Without a password before, there is nothing to continue.
    read('/api/auth/pending').catch(() => router.replace('/login'));
  });

  async function verify() {
    const totpCode = draft.now.totpCode.replaceAll(' ', '');
    isWrong = false;
    const { status } = await ask<{ status: string }>('POST', '/api/auth/verify-2fa', { totpCode });
    if (status === 'success') {
      location.replace('/');
      return;
    }
    if (status === 'PENDING_LOGIN_EXPIRED') {
      messages.warn(t('auth.login.expired'));
      router.replace('/login');
      throw new Cancelled();
    }
    isWrong = true;
    draft.now.totpCode = '';
  }

  const cancel = () =>
    act(async () => {
      await ask('POST', '/api/auth/cancel');
      router.replace('/login');
    });
</script>

<Door title={t('panel.code.title')}>
  <DoorForm answer={t('auth.login.signIn')} action={() => draft.submit(verify)}>
    <!-- svelte-ignore a11y_autofocus -->
    <TextField
      label={t('auth.twoFactor.code')}
      hint={t('account.twoFactor.codeDescription')}
      problem={draft.problemOf('totpCode') ??
        (isWrong ? t('auth.login.twoFactor.invalid') : undefined)}
      inputmode="numeric"
      autocomplete="one-time-code"
      autofocus
      required
      bind:value={draft.now.totpCode}
    />
  </DoorForm>
  <div class="stack">
    <ActionButton action={cancel}>{t('common.actions.cancel')}</ActionButton>
  </div>
</Door>
