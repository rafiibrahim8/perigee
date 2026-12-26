<script lang="ts">
  import { downloadAddress, readClient } from '../../lib/clients.ts';
  import { timeAgo } from '../../lib/format.ts';
  import { live } from '../../lib/live.svelte.ts';
  import { session } from '../../lib/session.svelte.ts';
  import { t } from '../../lib/texts.svelte.ts';
  import ConfigurationDialog from '../../parts/ConfigurationDialog.svelte';
  import Loaded from '../../parts/Loaded.svelte';
  import OneTimeLinkDialog from '../../parts/OneTimeLinkDialog.svelte';
  import Page from '../../parts/Page.svelte';
  import QrDialog from '../../parts/QrDialog.svelte';
  import ClientForm from './ClientForm.svelte';

  interface Props {
    id: number;
  }
  const { id }: Props = $props();

  let open = $state<'qr' | 'configuration' | 'link'>();
  const client = $derived(live.clients.find((client) => client.id === id));
  const close = () => (open = undefined);

  const status = $derived.by(() => {
    if (!client) return undefined;
    if (!client.enabled) return t('clients.status.disabled');
    const state = t(client.isConnected ? 'clients.status.online' : 'clients.status.offline');
    if (!client.latestHandshakeAt) return state;
    const lastHandshake = `${t('panel.client.lastHandshake')}: ${timeAgo(client.latestHandshakeAt)}`;
    return [state, lastHandshake, client.endpoint].filter(Boolean).join(', ');
  });

  const places = $derived([
    { id: 'traffic', name: t('panel.traffic.title') },
    { id: 'basics', name: t('common.form.sections.general') },
    { id: 'access', name: t('panel.client.access') },
    { id: 'connection', name: t('admin.config.connection') },
    { id: 'keys', name: t('clients.keys.title') },
    ...(session.information?.isAwg ? [{ id: 'obfuscation', name: 'AmneziaWG' }] : []),
    { id: 'hooks', name: t('clients.hooks.title') },
  ]);

  $effect(() => live.watch());
</script>

<Page
  title={client?.name ?? t('panel.client.title')}
  description={status}
  label={t('panel.client.title')}
  {places}
>
  {#snippet actions()}
    {#if client}
      {#if client.hasPrivateKey}
        <button type="button" class="button" onclick={() => (open = 'qr')}>
          {t('panel.qr.short')}
        </button>
      {/if}
      <a class="button" href={downloadAddress(id)} download>{t('panel.download')}</a>
      <button type="button" class="button" onclick={() => (open = 'configuration')}>
        {t('clients.configuration.view')}
      </button>
      <button type="button" class="button" onclick={() => (open = 'link')}>
        {t('validation.otl')}
      </button>
    {/if}
  {/snippet}
  <Loaded load={() => readClient(id)}>
    {#snippet children(saved)}
      <ClientForm {saved} {client} />
    {/snippet}
  </Loaded>
</Page>

{#if client && open === 'qr'}
  <QrDialog {client} onclose={close} />
{:else if client && open === 'configuration'}
  <ConfigurationDialog {client} onclose={close} />
{:else if client && open === 'link'}
  <OneTimeLinkDialog {client} onclose={close} />
{/if}
