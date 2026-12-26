<script lang="ts">
  import { untrack } from 'svelte';
  import { ask, read } from '../../lib/api.ts';
  import { Draft } from '../../lib/draft.svelte.ts';
  import { DEFAULT_JUNK, DEFAULT_PACKETS, JUNK, PACKETS } from '../../lib/obfuscation.ts';
  import { session } from '../../lib/session.svelte.ts';
  import { t } from '../../lib/texts.svelte.ts';
  import { tunnel } from '../../lib/tunnel.svelte.ts';
  import type { ClientDefaults } from '../../lib/types.ts';
  import ListField from '../../parts/ListField.svelte';
  import NumberField from '../../parts/NumberField.svelte';
  import SaveBar from '../../parts/SaveBar.svelte';
  import SwitchField from '../../parts/SwitchField.svelte';
  import TextField from '../../parts/TextField.svelte';
  import SuggestionsDialog from './SuggestionsDialog.svelte';

  const DEFAULTS = '/api/admin/userconfig';

  interface Props {
    saved: ClientDefaults;
  }
  const { saved }: Props = $props();

  const draft = new Draft(untrack(() => saved));
  let isChoosingHost = $state(false);

  async function save() {
    await draft.save(
      () => read<ClientDefaults>(DEFAULTS),
      (settings) => ask('POST', DEFAULTS, settings),
    );
    await Promise.all([tunnel.learnAddress(), tunnel.refresh()]);
  }
</script>

<section class="group">
  <h2>{t('panel.server.everyClient')}</h2>
  <p>{t('panel.server.everyClientHint')}</p>
  <div class="row">
    <div class="host">
      <TextField
        label={t('wireguard.fields.host')}
        hint={t('admin.config.host.description')}
        problem={draft.problemOf('host')}
        bind:value={draft.now.host}
      />
      <button type="button" class="button" onclick={() => (isChoosingHost = true)}>
        {t('admin.config.suggest.label')}
      </button>
    </div>
    <NumberField
      label={t('wireguard.fields.port')}
      hint={t('admin.config.port.description')}
      problem={draft.problemOf('port')}
      bind:value={draft.now.port as number | null}
    />
  </div>
  <ListField
    label={t('wireguard.fields.allowedIps')}
    hint={t('admin.config.allowedIps.description')}
    problem={draft.problemOf('defaultAllowedIps')}
    bind:value={draft.now.defaultAllowedIps as string[] | null}
  />
  <ListField
    label={t('wireguard.fields.dns')}
    hint={t('admin.config.dns.description')}
    problem={draft.problemOf('defaultDns')}
    bind:value={draft.now.defaultDns as string[] | null}
  />
</section>

<section class="group">
  <h2>{t('panel.server.newClients')}</h2>
  <div class="row">
    <NumberField
      label={t('wireguard.fields.mtu')}
      hint={t('admin.config.mtu.description')}
      problem={draft.problemOf('defaultMtu')}
      bind:value={draft.now.defaultMtu}
    />
    <NumberField
      label={t('wireguard.fields.persistentKeepalive')}
      hint={t('admin.config.persistentKeepalive.description')}
      problem={draft.problemOf('defaultPersistentKeepalive')}
      bind:value={draft.now.defaultPersistentKeepalive as number | null}
    />
  </div>
  <SwitchField
    label={t('admin.config.generatePreSharedKey.label')}
    bind:value={draft.now.defaultGeneratePreSharedKey}
  >
    {t('admin.config.generatePreSharedKey.description')}
  </SwitchField>
</section>

{#if session.information?.isAwg}
  <section class="group">
    <h2>{t('wireguard.obfuscation.title')}</h2>
    <div class="row">
      {#each JUNK as name (name)}
        <NumberField
          label={t(`wireguard.obfuscation.${name}.label`)}
          hint={t(`wireguard.obfuscation.${name}.description`)}
          problem={draft.problemOf(DEFAULT_JUNK[name])}
          bind:value={draft.now[DEFAULT_JUNK[name]]}
        />
      {/each}
    </div>
    <div class="row">
      {#each PACKETS as name (name)}
        <TextField
          label={t(`wireguard.obfuscation.${name}.label`)}
          hint={t(`wireguard.obfuscation.${name}.description`)}
          problem={draft.problemOf(DEFAULT_PACKETS[name])}
          nullable
          spellcheck="false"
          bind:value={draft.now[DEFAULT_PACKETS[name]]}
        />
      {/each}
    </div>
  </section>
{/if}

<SaveBar {draft} {save} />

{#if isChoosingHost}
  <SuggestionsDialog
    choose={(host) => (draft.now.host = host)}
    onclose={() => (isChoosingHost = false)}
  />
{/if}

<style>
  .host {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    gap: 8px;
  }
  /* Next to the field, below its label. */
  .host .button {
    align-self: start;
    margin-top: calc(1.45em + 6px);
  }
</style>
