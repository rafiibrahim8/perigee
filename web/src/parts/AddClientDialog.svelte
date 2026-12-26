<script lang="ts">
  import { act } from '../lib/act.ts';
  import { addClient } from '../lib/clients.ts';
  import { Draft } from '../lib/draft.svelte.ts';
  import { t } from '../lib/texts.svelte.ts';
  import Dialog from './Dialog.svelte';
  import FormActions from './FormActions.svelte';
  import MomentField from './MomentField.svelte';
  import QrDialog from './QrDialog.svelte';
  import TextField from './TextField.svelte';

  interface Props {
    onclose: () => void;
  }
  const { onclose }: Props = $props();

  const draft = new Draft({ name: '', expiresAt: null as string | null, publicKey: '' });
  let added = $state.raw<{ id: number; name: string }>();

  async function add() {
    const { name, publicKey } = draft.now;
    const id = await addClient($state.snapshot(draft.now));
    // Whoever has its own key only needs a template, which has no QR code.
    if (publicKey.trim() === '') added = { id, name };
    else onclose();
  }
</script>

{#if added}
  <QrDialog client={added} {onclose} />
{:else}
  <Dialog title={t('clients.create.title')} {onclose}>
    <form onsubmit={(event) => event.preventDefault()}>
      <TextField
        label={t('clients.fields.name.label')}
        problem={draft.problemOf('name')}
        required
        bind:value={draft.now.name}
      />
      <MomentField
        label={t('clients.fields.expiresAt.label')}
        hint={t('panel.client.neverExpires')}
        problem={draft.problemOf('expiresAt')}
        bind:value={draft.now.expiresAt}
      />
      <TextField
        label={t('clients.keys.publicKey')}
        hint={t('clients.create.publicKeyHint')}
        problem={draft.problemOf('publicKey')}
        autocomplete="off"
        spellcheck="false"
        bind:value={draft.now.publicKey}
      />
      <FormActions
        answer={t('clients.create.action')}
        action={() => act(() => draft.submit(add), t('clients.create.success'))}
        {onclose}
      />
    </form>
  </Dialog>
{/if}
