<script lang="ts">
  import { untrack } from 'svelte';
  import { act } from '../lib/act.ts';
  import { readConfiguration, withoutKeys } from '../lib/clients.ts';
  import { copyText } from '../lib/clipboard.ts';
  import { t } from '../lib/texts.svelte.ts';
  import ActionButton from './ActionButton.svelte';
  import Dialog from './Dialog.svelte';

  interface Props {
    client: { id: number; name: string; hasPrivateKey: boolean };
    onclose: () => void;
  }
  const { client, onclose }: Props = $props();

  let configuration = $state<string>();

  // Once, although everything known about the client is renewed all the time.
  const id = untrack(() => client.id);
  void load();

  async function load() {
    if (!(await act(async () => (configuration = await readConfiguration(id))))) onclose();
  }
</script>

<Dialog
  title={client.name}
  description={t(
    client.hasPrivateKey ? 'clients.configuration.title' : 'clients.configuration.template',
  )}
  {onclose}
>
  {#if configuration === undefined}
    <p class="pending" role="status">{t('common.loading')}</p>
  {:else}
    <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
    <pre tabindex="0">{withoutKeys(configuration, t('panel.configuration.hidden'))}</pre>
  {/if}
  <div class="actions">
    <button type="button" class="button" onclick={onclose}>{t('panel.close')}</button>
    <ActionButton
      kind="main"
      disabled={configuration === undefined}
      action={() => copyText(configuration ?? '')}
    >
      {t('panel.configuration.copy')}
    </ActionButton>
  </div>
</Dialog>

<style>
  pre {
    max-height: 50vh;
    margin: 0;
    padding: 14px;
    border: 1px solid var(--line);
    border-radius: var(--corner);
    background: var(--raise);
    overflow: auto;
    font-size: 13px;
    overflow-wrap: normal;
  }
</style>
