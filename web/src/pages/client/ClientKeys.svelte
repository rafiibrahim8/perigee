<script lang="ts">
  import { untrack } from 'svelte';
  import {
    createPresharedKey,
    keepKeyOnDevice,
    manageKey,
    readClient,
    removePresharedKey,
    replacePublicKey,
    rotateKeyPair,
  } from '../../lib/clients.ts';
  import { copyText } from '../../lib/clipboard.ts';
  import { live } from '../../lib/live.svelte.ts';
  import { t } from '../../lib/texts.svelte.ts';
  import type { ClientDetails } from '../../lib/types.ts';
  import ActionButton from '../../parts/ActionButton.svelte';
  import Question from '../../parts/Question.svelte';
  import PublicKeyDialog from './PublicKeyDialog.svelte';

  interface Props {
    saved: ClientDetails;
    name: string;
  }
  const { saved, name }: Props = $props();

  type Change =
    | 'rotateKeyPair'
    | 'useDeviceKey'
    | 'useManagedKey'
    | 'replacePublicKey'
    | 'addPreSharedKey'
    | 'rotatePreSharedKey'
    | 'removePreSharedKey';

  // Keys change at once and by themselves, unlike the other settings.
  let client = $state.raw(untrack(() => saved));
  let asking = $state<Change>();

  const close = () => (asking = undefined);

  async function change(action: () => Promise<unknown>) {
    try {
      await action();
    } finally {
      // Someone else may have changed the keys, which is why it was refused.
      client = await readClient(client.id);
      await live.refresh();
    }
  }

  const actions = {
    rotateKeyPair: () => rotateKeyPair(client.id),
    useManagedKey: () => manageKey(client.id, client.publicKey),
    addPreSharedKey: () => createPresharedKey(client.id),
    rotatePreSharedKey: () => createPresharedKey(client.id),
    removePreSharedKey: () => removePresharedKey(client.id),
  };
</script>

{#snippet choice(name: Change, kind = '')}
  <button type="button" class="button {kind}" onclick={() => (asking = name)}>
    {t(`clients.keys.actions.${name}.label`)}
  </button>
{/snippet}

<section class="group" id="keys">
  <h2>{t('clients.keys.title')}</h2>
  <ul class="lines">
    <li>
      <div>
        <strong>{t('clients.keys.publicKey')}</strong>
        <p><code>{client.publicKey}</code></p>
      </div>
      <div class="actions">
        <ActionButton action={() => copyText(client.publicKey)}>
          {t('common.clipboard.copy')}
        </ActionButton>
        {@render choice(client.hasPrivateKey ? 'rotateKeyPair' : 'replacePublicKey')}
      </div>
    </li>
    <li>
      <div>
        <strong>{t('panel.keys.privateKey')}</strong>
        <p>{t(client.hasPrivateKey ? 'panel.keys.onServer' : 'panel.keys.onDevice')}</p>
      </div>
      {@render choice(client.hasPrivateKey ? 'useDeviceKey' : 'useManagedKey')}
    </li>
    <li>
      <div>
        <strong>{t('clients.keys.preSharedKey')}</strong>
        <p>
          {t(
            client.hasPreSharedKey
              ? 'clients.keys.preSharedKeySet'
              : 'clients.keys.preSharedKeyNone',
          )}
        </p>
      </div>
      <div class="actions">
        {#if client.hasPreSharedKey}
          {@render choice('rotatePreSharedKey')}
          {@render choice('removePreSharedKey', 'risky')}
        {:else}
          {@render choice('addPreSharedKey')}
        {/if}
      </div>
    </li>
  </ul>
</section>

{#if asking === 'useDeviceKey' || asking === 'replacePublicKey'}
  <PublicKeyDialog
    {name}
    kind={asking}
    current={client.publicKey}
    action={(publicKey) => {
      const send = asking === 'useDeviceKey' ? keepKeyOnDevice : replacePublicKey;
      return change(() => send(client.id, client.publicKey, publicKey));
    }}
    onclose={close}
  />
{:else if asking}
  {@const action = actions[asking]}
  <Question
    title={t(`clients.keys.actions.${asking}.label`)}
    description={t(`clients.keys.actions.${asking}.description`, { name })}
    answer={t(`clients.keys.actions.${asking}.label`)}
    success={t('clients.keys.updated')}
    isDestructive={asking === 'removePreSharedKey'}
    action={() => change(action)}
    onclose={close}
  />
{/if}
