<script lang="ts">
  import { untrack } from 'svelte';
  import { act } from '../lib/act.ts';
  import { createOneTimeLink } from '../lib/clients.ts';
  import { copyText } from '../lib/clipboard.ts';
  import { dayAndTime } from '../lib/format.ts';
  import { t } from '../lib/texts.svelte.ts';
  import ActionButton from './ActionButton.svelte';
  import Dialog from './Dialog.svelte';
  import TextField from './TextField.svelte';

  interface Props {
    client: { id: number; name: string };
    onclose: () => void;
  }
  const { client, onclose }: Props = $props();

  let address = $state('');
  let expiresAt = $state<string>();

  // Once, although everything known about the client is renewed all the time.
  const id = untrack(() => client.id);
  void create();

  async function create() {
    const isCreated = await act(async () => {
      const link = await createOneTimeLink(id);
      address = `${location.origin}/cnf/${link.oneTimeLink}`;
      expiresAt = link.expiresAt;
    });
    if (!isCreated) onclose();
  }
</script>

<Dialog title={t('validation.otl')} description={t('panel.link.explanation')} {onclose}>
  <TextField
    label={client.name}
    hint={expiresAt && `${t('clients.fields.expiresAt.label')}: ${dayAndTime(expiresAt)}`}
    value={address}
    readonly
  />
  <div class="actions">
    <button type="button" class="button" onclick={onclose}>{t('panel.close')}</button>
    <ActionButton kind="main" disabled={!address} action={() => copyText(address)}>
      {t('common.clipboard.copy')}
    </ActionButton>
  </div>
</Dialog>
