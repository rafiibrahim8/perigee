<script lang="ts">
  import { t } from '../../lib/texts.svelte.ts';
  import type { User } from '../../lib/types.ts';
  import DisableTwoFactorDialog from './DisableTwoFactorDialog.svelte';
  import EnableTwoFactorDialog from './EnableTwoFactorDialog.svelte';

  interface Props {
    user: User;
  }
  const { user }: Props = $props();

  let isChanging = $state(false);
  const close = () => (isChanging = false);
</script>

<section class="group">
  <h2>{t('auth.twoFactor.title')}</h2>
  <p>{t('panel.account.twoFactorHint')}</p>
  <ul class="lines">
    <li>
      <div>
        <strong>
          {t(user.totpVerified ? 'clients.status.enabled' : 'clients.status.disabled')}
        </strong>
      </div>
      <button
        type="button"
        class={['button', user.totpVerified ? 'risky' : 'main']}
        onclick={() => (isChanging = true)}
      >
        {t(
          user.totpVerified ? 'account.twoFactor.disable.label' : 'account.twoFactor.enable.label',
        )}
      </button>
    </li>
  </ul>
</section>

{#if isChanging}
  {#if user.totpVerified}
    <DisableTwoFactorDialog onclose={close} />
  {:else}
    <EnableTwoFactorDialog onclose={close} />
  {/if}
{/if}
