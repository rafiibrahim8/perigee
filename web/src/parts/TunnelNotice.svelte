<script lang="ts">
  import { live } from '../lib/live.svelte.ts';
  import { t } from '../lib/texts.svelte.ts';
  import { tunnel } from '../lib/tunnel.svelte.ts';
  import Notice from './Notice.svelte';
  import RestartDialog from './RestartDialog.svelte';

  let isAsking = $state(false);
  const vpn = $derived(tunnel.state);
  // Those who are not administrators only learn whether it runs.
  const canRestart = $derived(vpn?.isComplete !== undefined);

  const news = $derived.by(() => {
    if (!vpn) return undefined;
    if (vpn.advice) return { title: t('panel.tunnel.needsYou'), text: vpn.advice };
    if (!vpn.isRunning) return { title: t('panel.tunnel.down'), text: t('panel.tunnel.retries') };
    if (vpn.isComplete === false)
      return { title: t('panel.tunnel.incomplete'), text: t('panel.tunnel.retries') };
    if (vpn.restartRequired)
      return { title: t('admin.interface.restartRequired'), text: t('panel.tunnel.waiting') };
    return undefined;
  });
</script>

{#if live.isInterrupted}
  <div class="space">
    <Notice title={t('clients.list.connectionIssue')}>{t('clients.list.loadError')}</Notice>
  </div>
{/if}
{#if news}
  <div class="space">
    <Notice title={news.title} isUrgent={!vpn?.isRunning}>
      {news.text}
      {#snippet action()}
        {#if canRestart}
          <button type="button" class="button" onclick={() => (isAsking = true)}>
            {t('admin.interface.restart.label')}
          </button>
        {/if}
      {/snippet}
    </Notice>
  </div>
{/if}
{#if isAsking}<RestartDialog onclose={() => (isAsking = false)} />{/if}

<style>
  .space {
    margin-bottom: 18px;
  }
</style>
