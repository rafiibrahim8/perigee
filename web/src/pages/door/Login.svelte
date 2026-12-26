<script lang="ts">
  import { ask, read } from '../../lib/api.ts';
  import { Draft } from '../../lib/draft.svelte.ts';
  import { router } from '../../lib/router.svelte.ts';
  import { session } from '../../lib/session.svelte.ts';
  import { t } from '../../lib/texts.svelte.ts';
  import type { LoginMethods } from '../../lib/types.ts';
  import Loaded from '../../parts/Loaded.svelte';
  import TextField from '../../parts/TextField.svelte';
  import Door from './Door.svelte';
  import DoorForm from './DoorForm.svelte';
  import Protected from './Protected.svelte';

  const CHOICE = 'auto_launch';

  const draft = new Draft({ username: '', password: '', remember: false });
  async function loadMethods(): Promise<LoginMethods> {
    const [methods, setup] = await Promise.all([
      read<LoginMethods>('/api/auth/methods'),
      read<{ done: boolean }>('/api/setup/status'),
    ]);
    const provider = providerToLaunch(methods);
    if (provider && setup.done) location.replace(addressOf(provider));
    return methods;
  }

  /** `?auto_launch=false` shows this page anyway, and a name picks a provider. */
  function providerToLaunch(methods: LoginMethods): string | null {
    const wanted = new URLSearchParams(location.search).get(CHOICE);
    if (wanted && methods.providers?.[wanted]) return wanted;
    return wanted || session.hasLeft ? null : methods.autoLaunchProvider;
  }

  const addressOf = (provider: string) => `/api/auth/${provider}`;

  async function signIn() {
    try {
      const { status } = await ask<{ status: string }>(
        'POST',
        '/api/auth/password',
        $state.snapshot(draft.now),
      );
      if (status === 'TOTP_REQUIRED') router.replace('/login/2fa');
      // Starts anew, because the panel decides whether the setup is complete.
      else location.replace('/');
    } catch (error) {
      draft.now.password = '';
      throw error;
    }
  }
</script>

<Protected>
  <Door title={t('auth.login.title')}>
    <Loaded load={loadMethods}>
      {#snippet children(methods)}
        {#if !methods.passwordDisabled}
          <DoorForm answer={t('auth.login.signIn')} action={() => draft.submit(signIn)}>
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
              problem={draft.problemOf('password')}
              type="password"
              autocomplete="current-password"
              required
              bind:value={draft.now.password}
            />
            <label>
              <input type="checkbox" bind:checked={draft.now.remember} />
              {t('auth.login.rememberMe')}
            </label>
          </DoorForm>
        {/if}
        {#if methods.providers}
          <div class="stack">
            {#each Object.entries(methods.providers) as [id, provider] (id)}
              <a class="button" href={addressOf(id)}>
                {t('auth.login.signInWith', { provider: provider.friendlyName })}
              </a>
            {/each}
          </div>
        {/if}
      {/snippet}
    </Loaded>
  </Door>
</Protected>

<style>
  label {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  label input {
    width: 18px;
    height: 18px;
    accent-color: var(--link);
  }
</style>
