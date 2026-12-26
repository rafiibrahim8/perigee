<script lang="ts">
  import { act } from '../../lib/act.ts';
  import { ask, checkDeparture } from '../../lib/api.ts';
  import { confirmed } from '../../lib/confirmation.svelte.ts';
  import { session } from '../../lib/session.svelte.ts';
  import { t } from '../../lib/texts.svelte.ts';
  import type { LoginMethods, User } from '../../lib/types.ts';
  import ActionButton from '../../parts/ActionButton.svelte';
  import Question from '../../parts/Question.svelte';

  interface Props {
    user: User;
    methods: LoginMethods;
  }
  const { user, methods }: Props = $props();

  let isUnlinking = $state(false);
  const providers = $derived(Object.entries(methods.providers ?? {}));
  const linked = $derived(user.oauthProvider);
  // Otherwise, nobody could sign in to this account any more.
  const canUnlink = $derived(user.hasPassword && !methods.passwordDisabled);
  const nameOf = (id: string) => methods.providers?.[id]?.friendlyName ?? id;

  const link = (provider: string) =>
    act(async () => {
      const address = `/api/auth/${provider}?link=true`;
      await confirmed(() => checkDeparture(address));
      location.assign(address);
    });

  async function unlink() {
    await ask('POST', '/api/auth/unlink');
    await session.refresh();
  }
</script>

{#if providers.length > 0 || linked}
  <section class="group">
    <h2>{t('auth.external.title')}</h2>
    <ul class="lines">
      {#if linked}
        <li>
          <div>
            <strong>{t('account.external.linkedWith', { provider: nameOf(linked) })}</strong>
            {#if !canUnlink}<p>{t('account.password.add')}</p>{/if}
            {#if !methods.providers?.[linked]}<p>{t('account.external.providerDisabled')}</p>{/if}
          </div>
          <button
            type="button"
            class="button risky"
            disabled={!canUnlink}
            onclick={() => (isUnlinking = true)}
          >
            {t('account.external.unlink')}
          </button>
        </li>
      {:else}
        {#each providers as [id, provider] (id)}
          <li>
            <div><strong>{provider.friendlyName}</strong></div>
            <ActionButton action={() => link(id)}>
              {t('panel.account.link')}<span class="spoken"> {provider.friendlyName}</span>
            </ActionButton>
          </li>
        {/each}
      {/if}
    </ul>
  </section>
{/if}

{#if isUnlinking && linked}
  <Question
    title={t('account.external.unlink')}
    description={t('panel.account.unlinking', { provider: nameOf(linked) })}
    answer={t('account.external.unlink')}
    success={t('common.notifications.saved')}
    isDestructive
    action={unlink}
    onclose={() => (isUnlinking = false)}
  />
{/if}
