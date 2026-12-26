<script lang="ts">
  import { act } from '../../lib/act.ts';
  import { statusOf } from '../../lib/client-query.ts';
  import { allowClient, downloadAddress, pageOf } from '../../lib/clients.ts';
  import { dayAndTime, size, timeAgo } from '../../lib/format.ts';
  import { type LiveClient, downloadOf, uploadOf } from '../../lib/live.svelte.ts';
  import { session } from '../../lib/session.svelte.ts';
  import { t } from '../../lib/texts.svelte.ts';
  import QrDialog from '../../parts/QrDialog.svelte';
  import Switch from '../../parts/Switch.svelte';
  import Card from './Card.svelte';

  interface Props {
    client: LiveClient;
  }
  const { client }: Props = $props();

  let isQrShown = $state(false);

  const facts = $derived([
    [t('clients.fields.address.label'), client.ipv4Address],
    [
      t('panel.client.lastHandshake'),
      client.latestHandshakeAt ? timeAgo(client.latestHandshakeAt) : t('panel.never'),
    ],
    [t('panel.traffic.total'), size((client.transferRx ?? 0) + (client.transferTx ?? 0))],
    [
      t('clients.fields.expiresAt.label'),
      client.expiresAt ? dayAndTime(client.expiresAt) : t('panel.never'),
    ],
  ] as const);
</script>

<Card
  name={client.name}
  status={t(`clients.status.${statusOf(client)}`)}
  download={downloadOf(client)}
  upload={uploadOf(client)}
  {facts}
>
  {#snippet control()}
    <Switch
      label={t('clients.status.enabled')}
      isOn={client.enabled}
      disabled={!session.isAdministrator}
      onchange={(isOn) => void act(() => allowClient(client.id, isOn))}
    />
  {/snippet}
  {#snippet actions()}
    {#if client.hasPrivateKey}
      <button type="button" class="button main" onclick={() => (isQrShown = true)}>
        {t('clients.configuration.showQrCode')}
      </button>
    {/if}
    <a
      class={['button', { main: !client.hasPrivateKey }]}
      href={downloadAddress(client.id)}
      download
    >
      {t('panel.download')}
    </a>
    <a class="button" href={pageOf(client.id)}>{t('panel.edit')}</a>
  {/snippet}
</Card>

{#if isQrShown}<QrDialog {client} onclose={() => (isQrShown = false)} />{/if}
