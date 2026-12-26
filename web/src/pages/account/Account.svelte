<script lang="ts">
  import { act } from '../../lib/act.ts';
  import { read } from '../../lib/api.ts';
  import { router } from '../../lib/router.svelte.ts';
  import { ACCOUNT_SECTIONS } from '../../lib/sections.ts';
  import { session } from '../../lib/session.svelte.ts';
  import { t } from '../../lib/texts.svelte.ts';
  import type { LoginMethods, Session } from '../../lib/types.ts';
  import ActionButton from '../../parts/ActionButton.svelte';
  import Loaded from '../../parts/Loaded.svelte';
  import Page from '../../parts/Page.svelte';
  import Appearance from './Appearance.svelte';
  import OtherLogins from './OtherLogins.svelte';
  import PasswordForm from './PasswordForm.svelte';
  import ProfileForm from './ProfileForm.svelte';
  import Sessions from './Sessions.svelte';
  import TwoFactor from './TwoFactor.svelte';
  import WrongCodes from './WrongCodes.svelte';

  const user = $derived(session.user);

  async function load(path: string) {
    switch (path) {
      case '/me':
        return { path } as const;
      case '/me/sign-in': {
        const [methods, wrongCodes] = await Promise.all([
          read<LoginMethods>('/api/auth/methods'),
          countWrongCodes(),
        ]);
        return { path, methods, wrongCodes } as const;
      }
      case '/me/sessions':
        return { path, sessions: await read<Session[]>('/api/me/sessions') } as const;
      default:
        return { path: '/me/appearance' } as const;
    }
  }

  /** Only a warning, without which the rest still works. */
  async function countWrongCodes(): Promise<number> {
    try {
      return (await read<{ wrongCodes: number }>('/api/me/warnings')).wrongCodes;
    } catch {
      return 0;
    }
  }
</script>

<Page
  title={t('account.title')}
  description={t('panel.account.signedInAs', { name: user?.username ?? '' })}
  label={t('account.title')}
  sections={ACCOUNT_SECTIONS}
>
  {#snippet actions()}
    <ActionButton action={() => act(() => session.signOut())}>{t('auth.logout')}</ActionButton>
  {/snippet}
  {#if user}
    <Loaded load={() => load(router.path)}>
      {#snippet children(section)}
        {#if section.path === '/me'}
          <ProfileForm {user} />
        {:else if section.path === '/me/sign-in'}
          <WrongCodes count={section.wrongCodes} />
          <PasswordForm {user} />
          <TwoFactor {user} />
          <OtherLogins {user} methods={section.methods} />
        {:else if section.path === '/me/sessions'}
          <Sessions saved={section.sessions} />
        {:else}
          <Appearance />
        {/if}
      {/snippet}
    </Loaded>
  {/if}
</Page>
