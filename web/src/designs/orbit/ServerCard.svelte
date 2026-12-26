<script lang="ts">
  import { size } from '../../lib/format.ts';
  import { downloadOf, live, trafficOf, uploadOf } from '../../lib/live.svelte.ts';
  import type { LiveClient } from '../../lib/live.svelte.ts';
  import { session } from '../../lib/session.svelte.ts';
  import { t } from '../../lib/texts.svelte.ts';
  import { tunnel } from '../../lib/tunnel.svelte.ts';
  import RestartDialog from '../../parts/RestartDialog.svelte';
  import Card from './Card.svelte';

  let isRestarting = $state(false);

  const total = (amount: (client: LiveClient) => number) =>
    live.clients.reduce((sum, client) => sum + amount(client), 0);
  const connected = $derived(live.clients.filter((client) => client.isConnected));
  const busiest = $derived.by(() => {
    const active = connected.filter((client) => trafficOf(client) > 0);
    return active.toSorted((first, second) => trafficOf(second) - trafficOf(first))[0];
  });
  const status = $derived(
    tunnel.state
      ? t(tunnel.state.isRunning ? 'panel.server.running' : 'panel.server.down', {
          name: tunnel.state.name,
        })
      : t('common.loading'),
  );
  const facts = $derived([
    [t('clients.fields.address.label'), tunnel.address?.host ?? location.hostname],
    [
      t('clients.status.online'),
      t('panel.server.connected', { count: connected.length, total: live.clients.length }),
    ],
    [
      t('panel.traffic.total'),
      size(total((client) => (client.transferRx ?? 0) + (client.transferTx ?? 0))),
    ],
    [t('panel.server.busiest'), busiest?.name ?? t('panel.nobody')],
  ] as const);
</script>

<Card
  name={t('panel.server.title')}
  {status}
  download={total(downloadOf)}
  upload={total(uploadOf)}
  {facts}
>
  {#snippet actions()}
    {#if session.isAdministrator}
      <a class="button main" href="/admin/interface">{t('panel.server.settings')}</a>
      <button type="button" class="button" onclick={() => (isRestarting = true)}>
        {t('panel.server.restart')}
      </button>
      <a class="button" href="/admin/log">{t('panel.log.title')}</a>
    {/if}
  {/snippet}
</Card>

{#if isRestarting}<RestartDialog onclose={() => (isRestarting = false)} />{/if}
