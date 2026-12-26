<script lang="ts">
  import { act } from '../../lib/act.ts';
  import { ask } from '../../lib/api.ts';
  import { confirmed } from '../../lib/confirmation.svelte.ts';
  import { Draft } from '../../lib/draft.svelte.ts';
  import { session } from '../../lib/session.svelte.ts';
  import { t } from '../../lib/texts.svelte.ts';
  import type { User } from '../../lib/types.ts';
  import Notice from '../../parts/Notice.svelte';
  import TextField from '../../parts/TextField.svelte';

  interface Props {
    user: User;
  }
  const { user }: Props = $props();

  const empty = { currentPassword: null as string | null, newPassword: '', confirmPassword: '' };
  const draft = new Draft(empty);
  let hasChanged = $state(false);

  async function change() {
    const form = $state.snapshot(draft.now);
    await confirmed(() => ask('POST', '/api/me/password', form));
    draft.start(empty);
    hasChanged = true;
    await session.refresh();
  }
  const submit = () => act(() => draft.submit(change), t('common.notifications.saved'));
</script>

<form
  class="group"
  onsubmit={(event) => {
    event.preventDefault();
    void submit();
  }}
>
  <h2>{t(user.hasPassword ? 'account.password.update' : 'account.password.add')}</h2>
  <p>{t('panel.account.passwordHint')}</p>
  {#if hasChanged && user.oauthProvider}
    <!-- Whoever stole the password may also have linked an account of their own. -->
    <Notice title={t('account.external.linkedWith', { provider: user.oauthProvider })}>
      {t('panel.account.stillLinked')}
    </Notice>
  {/if}
  <!-- Password managers need to know whose password this is. -->
  <input
    class="spoken"
    autocomplete="username"
    value={user.username}
    readonly
    tabindex="-1"
    aria-hidden="true"
  />
  <div class="row">
    {#if user.hasPassword}
      <TextField
        label={t('account.password.current')}
        problem={draft.problemOf('currentPassword')}
        type="password"
        autocomplete="current-password"
        nullable
        bind:value={draft.now.currentPassword}
      />
    {/if}
    <TextField
      label={t('common.fields.newPassword')}
      hint={t('panel.password.hint')}
      problem={draft.problemOf('newPassword')}
      type="password"
      autocomplete="new-password"
      bind:value={draft.now.newPassword}
    />
    <TextField
      label={t('common.fields.confirmPassword')}
      problem={draft.problemOf('confirmPassword')}
      type="password"
      autocomplete="new-password"
      bind:value={draft.now.confirmPassword}
    />
  </div>
  <div class="actions">
    <button class="button main" disabled={!draft.isChanged}>
      {t(user.hasPassword ? 'account.password.update' : 'account.password.add')}
    </button>
  </div>
</form>
