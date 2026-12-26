<script lang="ts">
  import { untrack } from 'svelte';
  import { deleteClient, readClient, saveClient } from '../../lib/clients.ts';
  import { Draft } from '../../lib/draft.svelte.ts';
  import { size } from '../../lib/format.ts';
  import type { LiveClient } from '../../lib/live.svelte.ts';
  import { router } from '../../lib/router.svelte.ts';
  import { session } from '../../lib/session.svelte.ts';
  import { t } from '../../lib/texts.svelte.ts';
  import { tunnel } from '../../lib/tunnel.svelte.ts';
  import type { ClientDetails } from '../../lib/types.ts';
  import HookFields from '../../parts/HookFields.svelte';
  import ListField from '../../parts/ListField.svelte';
  import MomentField from '../../parts/MomentField.svelte';
  import NumberField from '../../parts/NumberField.svelte';
  import PeerObfuscation from '../../parts/PeerObfuscation.svelte';
  import Question from '../../parts/Question.svelte';
  import SaveBar from '../../parts/SaveBar.svelte';
  import SwitchField from '../../parts/SwitchField.svelte';
  import TextField from '../../parts/TextField.svelte';
  import TrafficChart from '../../parts/TrafficChart.svelte';
  import ClientKeys from './ClientKeys.svelte';

  interface Props {
    saved: ClientDetails;
    client: LiveClient | undefined;
  }
  const { saved, client }: Props = $props();

  const id = $derived(saved.id);
  const draft = new Draft(untrack(() => saved));
  const isLimited = $derived(!session.isAdministrator);
  const cannotBeFound = $derived(tunnel.state?.unknownHosts?.includes(id));
  let isDeleting = $state(false);

  /** Without an entry, the default of the server applies, like in wg-easy. */
  const orDefault = (list: string[] | null) => (list?.length ? list : null);

  async function save() {
    await draft.save(
      () => readClient(id),
      ({ dns, allowedIps, ...settings }) =>
        saveClient(id, {
          ...settings,
          dns: orDefault(dns),
          allowedIps: orDefault(allowedIps),
        }),
    );
    void tunnel.refresh();
  }
</script>

<section class="group" id="traffic">
  <h2>{t('panel.traffic.title')}</h2>
  <p>
    {t('clients.traffic.totalDownload', { total: size(client?.transferTx ?? 0) })},
    {t('clients.traffic.totalUpload', { total: size(client?.transferRx ?? 0) })}
  </p>
  <div class="charts">
    <TrafficChart name={t('clients.traffic.download')} speeds={client?.downloads ?? []} />
    <TrafficChart name={t('clients.traffic.upload')} speeds={client?.uploads ?? []} />
  </div>
</section>

<section class="group" id="basics">
  <h2>{t('common.form.sections.general')}</h2>
  {#if isLimited}<p>{t('panel.client.limited')}</p>{/if}
  <div class="row">
    <TextField
      label={t('clients.fields.name.label')}
      problem={draft.problemOf('name')}
      bind:value={draft.now.name}
    />
    <MomentField
      label={t('clients.fields.expiresAt.label')}
      hint={t('panel.client.neverExpires')}
      problem={draft.problemOf('expiresAt')}
      disabled={isLimited}
      bind:value={draft.now.expiresAt}
    />
  </div>
  <SwitchField
    label={t('clients.status.enabled')}
    disabled={isLimited}
    bind:value={draft.now.enabled}
  >
    {t('panel.client.allowed')}
  </SwitchField>
  <div class="row">
    <TextField
      label={t('validation.client.address4')}
      problem={draft.problemOf('ipv4Address')}
      disabled={isLimited}
      bind:value={draft.now.ipv4Address}
    />
    <TextField
      label={t('validation.client.address6')}
      problem={draft.problemOf('ipv6Address')}
      disabled={isLimited}
      bind:value={draft.now.ipv6Address}
    />
  </div>
</section>

<section class="group" id="access">
  <h2>{t('panel.client.access')}</h2>
  {#if isLimited}<p>{t('panel.client.limited')}</p>{/if}
  {#if session.information?.firewallEnabled}
    <ListField
      label={t('clients.fields.firewallIps.label')}
      hint={t('clients.fields.firewallIps.description')}
      problem={draft.problemOf('firewallIps')}
      placeholder="10.8.0.0/24, 192.168.1.10:443/tcp"
      disabled={isLimited}
      bind:value={draft.now.firewallIps}
    />
  {/if}
  <ListField
    label={t('clients.fields.serverAllowedIps.label')}
    hint={t('clients.fields.serverAllowedIps.description')}
    problem={draft.problemOf('serverAllowedIps')}
    placeholder="192.168.20.0/24"
    disabled={isLimited}
    bind:value={draft.now.serverAllowedIps}
  />
</section>

<section class="group" id="connection">
  <h2>{t('admin.config.connection')}</h2>
  <p>{t('panel.client.reload')}</p>
  <ListField
    label={t('wireguard.fields.allowedIps')}
    hint={t('clients.fields.allowedIps.description')}
    problem={draft.problemOf('allowedIps')}
    placeholder="0.0.0.0/0, ::/0"
    fallback={t('panel.client.useDefault')}
    disabled={isLimited}
    bind:value={draft.now.allowedIps}
  />
  <ListField
    label={t('wireguard.fields.dns')}
    hint={t('clients.fields.dns.description')}
    problem={draft.problemOf('dns')}
    placeholder="1.1.1.1, 2606:4700:4700::1111"
    fallback={t('panel.client.useDefault')}
    bind:value={draft.now.dns}
  />
  <div class="row">
    <NumberField
      label={t('wireguard.fields.mtu')}
      hint={t('clients.fields.mtu.description')}
      problem={draft.problemOf('mtu')}
      bind:value={draft.now.mtu}
    />
    <NumberField
      label={t('wireguard.fields.persistentKeepalive')}
      hint={t('clients.fields.persistentKeepalive.description')}
      problem={draft.problemOf('persistentKeepalive')}
      bind:value={draft.now.persistentKeepalive as number | null}
    />
  </div>
  <TextField
    label={t('panel.client.serverEndpoint')}
    hint={t('panel.client.serverEndpointHint')}
    problem={draft.problemOf('serverEndpoint') ??
      (cannotBeFound ? t('panel.client.unknownHost') : undefined)}
    placeholder="office.example.com:51820"
    nullable
    disabled={isLimited}
    bind:value={draft.now.serverEndpoint}
  />
</section>

<ClientKeys {saved} name={client?.name ?? saved.name} />

{#if session.information?.isAwg}
  <section class="group" id="obfuscation">
    <h2>{t('wireguard.obfuscation.title')}</h2>
    <PeerObfuscation {draft} />
  </section>
{/if}

<section class="group" id="hooks">
  <h2>{t('clients.hooks.title')}</h2>
  <p>{t('panel.client.hooks')}</p>
  <div class="row"><HookFields {draft} /></div>
</section>

<section class="group">
  <div class="delete">
    <p class="dim">{t('panel.client.deletion')}</p>
    <button type="button" class="button risky" onclick={() => (isDeleting = true)}>
      {t('clients.delete.title')}
    </button>
  </div>
</section>

<SaveBar {draft} {save} />

{#if isDeleting}
  <Question
    title={t('clients.delete.title')}
    description={t('clients.delete.description', { name: client?.name ?? saved.name })}
    answer={t('common.actions.delete')}
    isDestructive
    action={async () => {
      await deleteClient(id);
      router.replace('/');
    }}
    onclose={() => (isDeleting = false)}
  />
{/if}

<style>
  .charts {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(260px, 100%), 1fr));
    gap: 18px 32px;
  }
  .delete {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
  }
</style>
