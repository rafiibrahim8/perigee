<script lang="ts">
  import { ask, read } from '../../lib/api.ts';
  import { Draft } from '../../lib/draft.svelte.ts';
  import { router } from '../../lib/router.svelte.ts';
  import { t } from '../../lib/texts.svelte.ts';
  import type { LoginMethods } from '../../lib/types.ts';
  import Loaded from '../../parts/Loaded.svelte';
  import Notice from '../../parts/Notice.svelte';
  import TextField from '../../parts/TextField.svelte';
  import Door from './Door.svelte';
  import DoorForm from './DoorForm.svelte';

  const draft = new Draft({ username: '', password: '', confirmPassword: '' });

  async function create() {
    const form = $state.snapshot(draft.now);
    await ask('POST', '/api/setup/2', form);
    const { username, password } = form;
    const login = ask('POST', '/api/auth/password', { username, password, remember: false });
    // The account exists now, so trying again here could not work.
    const isSignedIn = await login.then(
      () => true,
      () => false,
    );
    router.replace(isSignedIn ? '/setup/3' : '/login');
  }
</script>

<Door title={t('panel.setup.account')}>
  <p class="dim">{t('panel.setup.step', { step: 1, total: 3 })}</p>
  <Loaded load={() => read<LoginMethods>('/api/auth/methods')}>
    {#snippet children(methods)}
      {#if methods.passwordDisabled}
        <Notice>{t('setup.enablePasswordSignIn')}</Notice>
      {:else}
        <p class="dim">{t('panel.setup.accountHint')}</p>
        <DoorForm answer={t('setup.createAccount')} action={() => draft.submit(create)}>
          <TextField
            label={t('common.fields.username')}
            problem={draft.problemOf('username')}
            autocomplete="username"
            autocapitalize="none"
            required
            bind:value={draft.now.username}
          />
          <TextField
            label={t('common.fields.password')}
            hint={t('panel.password.hint')}
            problem={draft.problemOf('password')}
            type="password"
            autocomplete="new-password"
            required
            bind:value={draft.now.password}
          />
          <TextField
            label={t('common.fields.confirmPassword')}
            problem={draft.problemOf('confirmPassword')}
            type="password"
            autocomplete="new-password"
            required
            bind:value={draft.now.confirmPassword}
          />
        </DoorForm>
      {/if}
    {/snippet}
  </Loaded>
</Door>
