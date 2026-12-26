<script lang="ts">
  import { read } from '../../lib/api.ts';
  import { router } from '../../lib/router.svelte.ts';
  import { SERVER_SECTIONS } from '../../lib/sections.ts';
  import { t } from '../../lib/texts.svelte.ts';
  import { tunnel } from '../../lib/tunnel.svelte.ts';
  import type {
    ClientDefaults,
    GeneralSettings,
    SecurityEvent,
    ServerHooks,
    ServerInterface,
  } from '../../lib/types.ts';
  import Loaded from '../../parts/Loaded.svelte';
  import Page from '../../parts/Page.svelte';
  import RestartDialog from '../../parts/RestartDialog.svelte';
  import DefaultsForm from './DefaultsForm.svelte';
  import GeneralForm from './GeneralForm.svelte';
  import HooksForm from './HooksForm.svelte';
  import InterfaceForm from './InterfaceForm.svelte';
  import SecurityLog from './SecurityLog.svelte';

  async function load(path: string) {
    switch (path) {
      case '/admin/interface':
        return { path, saved: await read<ServerInterface>('/api/admin/interface') } as const;
      case '/admin/config':
        return { path, saved: await read<ClientDefaults>('/api/admin/userconfig') } as const;
      case '/admin/hooks':
        return { path, saved: await read<ServerHooks>('/api/admin/hooks') } as const;
      case '/admin/general':
        return { path, saved: await read<GeneralSettings>('/api/admin/general') } as const;
      default:
        return {
          path: '/admin/log',
          events: await read<SecurityEvent[]>('/api/admin/security-events'),
        } as const;
    }
  }

  let isRestarting = $state(false);
  const status = $derived.by(() => {
    if (!tunnel.state) return undefined;
    const { name, isRunning } = tunnel.state;
    const state = t(isRunning ? 'panel.server.running' : 'panel.server.down', { name });
    const { host, port } = tunnel.address ?? {};
    return host ? `${state}, ${host}:${port}` : state;
  });
</script>

<Page
  title={t('panel.server.title')}
  description={status}
  label={t('panel.server.title')}
  sections={SERVER_SECTIONS}
>
  {#snippet actions()}
    <button type="button" class="button" onclick={() => (isRestarting = true)}>
      {t('panel.server.restart')}
    </button>
  {/snippet}
  <Loaded load={() => load(router.path)}>
    {#snippet children(section)}
      {#if section.path === '/admin/interface'}
        <InterfaceForm saved={section.saved} />
      {:else if section.path === '/admin/config'}
        <DefaultsForm saved={section.saved} />
      {:else if section.path === '/admin/hooks'}
        <HooksForm saved={section.saved} />
      {:else if section.path === '/admin/general'}
        <GeneralForm saved={section.saved} />
      {:else}
        <SecurityLog events={section.events} />
      {/if}
    {/snippet}
  </Loaded>
</Page>

{#if isRestarting}<RestartDialog onclose={() => (isRestarting = false)} />{/if}
