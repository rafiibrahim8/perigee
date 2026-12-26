<script lang="ts">
  import { untrack } from 'svelte';
  import { act } from '../lib/act.ts';
  import { readConfiguration } from '../lib/clients.ts';
  import { copyQrCode, saveQrCode } from '../lib/clipboard.ts';
  import { squaresOf } from '../lib/qr-code.ts';
  import { t } from '../lib/texts.svelte.ts';
  import ActionButton from './ActionButton.svelte';
  import Dialog from './Dialog.svelte';
  import QrCode from './QrCode.svelte';

  interface Props {
    client: { id: number; name: string };
    onclose: () => void;
  }
  const { client, onclose }: Props = $props();

  let configuration = $state<string>();
  const squares = $derived(configuration === undefined ? undefined : squaresOf(configuration));

  // Once, although everything known about the client is renewed all the time.
  const id = untrack(() => client.id);
  void load();

  async function load() {
    if (!(await act(async () => (configuration = await readConfiguration(id))))) onclose();
  }
</script>

<Dialog title={t('panel.qr.title', { name: client.name })} {onclose}>
  <QrCode
    {squares}
    isTooLong={configuration !== undefined && !squares}
    label={t('panel.qr.label', { name: client.name })}
  />
  <p class="dim">{t('panel.qr.secret')}</p>
  <div class="actions">
    <ActionButton disabled={!squares} action={() => squares && copyQrCode(squares)}>
      {t('clients.configuration.copyPng')}
    </ActionButton>
    <ActionButton
      disabled={!squares}
      action={() => squares && act(() => saveQrCode(squares, client.name))}
    >
      {t('clients.configuration.downloadPng')}
    </ActionButton>
    <button type="button" class="button main" onclick={onclose}>{t('panel.close')}</button>
  </div>
</Dialog>
