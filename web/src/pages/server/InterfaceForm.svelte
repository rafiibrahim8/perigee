<script lang="ts">
  import { untrack } from 'svelte';
  import { ask, read } from '../../lib/api.ts';
  import { Draft } from '../../lib/draft.svelte.ts';
  import { HEADERS, PADDINGS } from '../../lib/obfuscation.ts';
  import { session } from '../../lib/session.svelte.ts';
  import { t } from '../../lib/texts.svelte.ts';
  import { tunnel } from '../../lib/tunnel.svelte.ts';
  import type { ServerInterface } from '../../lib/types.ts';
  import NumberField from '../../parts/NumberField.svelte';
  import OptionalSwitchField from '../../parts/OptionalSwitchField.svelte';
  import PeerObfuscation from '../../parts/PeerObfuscation.svelte';
  import SaveBar from '../../parts/SaveBar.svelte';
  import SwitchField from '../../parts/SwitchField.svelte';
  import TextField from '../../parts/TextField.svelte';

  const INTERFACE = '/api/admin/interface';
  const CIDR = '/api/admin/interface/cidr';
  const RANGES: (keyof ServerInterface)[] = ['ipv4Cidr', 'ipv6Cidr'];
  const readInterface = () => read<ServerInterface>(INTERFACE);

  interface Props {
    saved: ServerInterface;
  }
  const { saved }: Props = $props();

  const draft = new Draft(untrack(() => saved));

  async function save() {
    const others = (Object.keys(draft.now) as (keyof ServerInterface)[]).filter(
      (field) => !RANGES.includes(field),
    );
    await draft.save(readInterface, (settings) => ask('POST', INTERFACE, settings), others);
    // The last step, because every client may get a new address.
    if (draft.hasChanged(...RANGES))
      await draft.save(readInterface, (settings) => ask('POST', CIDR, settings), RANGES);
    await Promise.all([tunnel.refresh(), session.learnAboutPanel()]);
  }
</script>

<section class="group">
  <h2>{t('panel.server.network')}</h2>
  <div class="row">
    <NumberField
      label={t('wireguard.fields.port')}
      hint={t('admin.interface.port.description')}
      problem={draft.problemOf('port')}
      bind:value={draft.now.port as number | null}
    />
    <TextField
      label={t('admin.interface.device.label')}
      hint={t('admin.interface.device.description')}
      problem={draft.problemOf('device')}
      bind:value={draft.now.device}
    />
  </div>
  <div class="row">
    <TextField
      label={t('panel.server.ipv4Range')}
      hint={t('panel.server.rangeHint')}
      problem={draft.problemOf('ipv4Cidr')}
      bind:value={draft.now.ipv4Cidr}
    />
    <TextField
      label={t('panel.server.ipv6Range')}
      problem={draft.problemOf('ipv6Cidr')}
      bind:value={draft.now.ipv6Cidr}
    />
  </div>
  <div class="row">
    <NumberField
      label={t('wireguard.fields.mtu')}
      hint={t('admin.interface.mtu.description')}
      problem={draft.problemOf('mtu')}
      bind:value={draft.now.mtu}
    />
    <TextField
      label={t('admin.interface.routingTable.label')}
      hint={t('admin.interface.routingTable.description')}
      problem={draft.problemOf('routingTable')}
      bind:value={draft.now.routingTable}
    />
  </div>
</section>

<section class="group">
  <SwitchField
    label={t('admin.interface.firewallEnabled.label')}
    bind:value={draft.now.firewallEnabled}
  >
    {t('admin.interface.firewallEnabled.description')}
  </SwitchField>
</section>

{#if session.information?.isAwg}
  <section class="group">
    <h2>{t('wireguard.obfuscation.title')}</h2>
    <div class="row">
      {#each PADDINGS as name (name)}
        <NumberField
          label={t(`wireguard.obfuscation.${name}.label`)}
          hint={t(`wireguard.obfuscation.${name}.description`)}
          problem={draft.problemOf(name)}
          bind:value={draft.now[name]}
        />
      {/each}
    </div>
    <div class="row">
      {#each HEADERS as name (name)}
        <TextField
          label={t(`wireguard.obfuscation.${name}.label`)}
          hint={t(`wireguard.obfuscation.${name}.description`)}
          problem={draft.problemOf(name)}
          nullable
          bind:value={draft.now[name]}
        />
      {/each}
    </div>
    <TextField
      label={t('wireguard.obfuscation.headerProtectionKey.label')}
      hint={t('wireguard.obfuscation.headerProtectionKey.description')}
      problem={draft.problemOf('headerProtectionKey')}
      nullable
      type="password"
      autocomplete="off"
      bind:value={draft.now.headerProtectionKey}
    />
    <OptionalSwitchField
      label={t('wireguard.obfuscation.randomTrailers.label')}
      hint={t('wireguard.obfuscation.randomTrailers.description')}
      bind:value={draft.now.randomTrailers}
    />
    <PeerObfuscation {draft} />
  </section>
{/if}

<SaveBar {draft} {save} />
