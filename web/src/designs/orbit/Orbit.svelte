<script lang="ts">
  import { live } from '../../lib/live.svelte.ts';
  import { t } from '../../lib/texts.svelte.ts';
  import AddClientButton from '../../parts/AddClientButton.svelte';
  import Navigation from '../../parts/Navigation.svelte';
  import TunnelNotice from '../../parts/TunnelNotice.svelte';
  import ClientCard from './ClientCard.svelte';
  import GroupCard from './GroupCard.svelte';
  import Map from './Map.svelte';
  import ServerCard from './ServerCard.svelte';

  /** Nobody means the server. Several share a place on the map. */
  let selected = $state.raw<readonly number[]>([]);

  const clients = $derived(live.clients.filter((client) => selected.includes(client.id)));
  const connected = $derived(live.clients.filter((client) => client.isConnected).length);
</script>

<Navigation>
  {#snippet action()}<AddClientButton />{/snippet}
</Navigation>
<main id="content" tabindex="-1">
  <div class="notices"><TunnelNotice /></div>
  <section aria-labelledby="summary">
    <h1 id="summary">
      {#if live.hasLoaded && live.clients.length === 0}
        {t('clients.list.empty')}
      {:else if live.hasLoaded}
        {t('panel.orbit.connected', { count: connected, total: live.clients.length })}
      {:else}
        {t('common.loading')}
      {/if}
    </h1>
    <p>{t('panel.orbit.explanation')}</p>
    <Map {selected} select={(ids) => (selected = ids)} />
  </section>
  <aside aria-label={t('panel.orbit.details')}>
    {#if clients.length > 1}
      <GroupCard {clients} select={(id) => (selected = [id])} />
    {:else if clients[0]}
      <ClientCard client={clients[0]} />
    {:else}
      <ServerCard />
    {/if}
  </aside>
</main>

<style>
  main {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 24px;
    padding: 4px 32px 32px;
  }
  main:focus {
    outline: none;
  }
  .notices {
    flex-basis: 100%;
  }
  .notices:empty {
    display: none;
  }
  section {
    flex: 999 1 560px;
    min-width: 0;
  }
  h1 {
    font-size: 34px;
  }
  p {
    margin: 6px 0 12px;
    color: var(--dim);
  }
  /* Always light, like the server in the middle. */
  aside {
    --text: #1a1433;
    --dim: #554c7a;
    --line: #d9d0f3;
    --field: #7c739e;
    --link: #4b37a6;
    --soft: #e2dbfa;
    --accent: #1a1433;
    --on-accent: #fff;
    --switch-off: #7c739e;
    --switch-knob: #fff;
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    flex: 1 1 340px;
    gap: 22px;
    min-width: 0;
    padding: 24px;
    border-radius: var(--panel-corner);
    background: #f4f1ff;
    color: var(--text);
  }
  :global([data-theme='light']) aside {
    background: #fff;
  }
  @media (max-width: 800px) {
    main {
      padding-inline: 16px;
    }
    h1 {
      font-size: 28px;
    }
  }
</style>
