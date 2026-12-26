<script lang="ts">
  import type { Snippet } from 'svelte';
  import { look } from '../lib/look.svelte.ts';
  import { router } from '../lib/router.svelte.ts';
  import { areasFor, isInArea } from '../lib/sections.ts';
  import { session } from '../lib/session.svelte.ts';
  import { t } from '../lib/texts.svelte.ts';
  import { tunnel } from '../lib/tunnel.svelte.ts';
  import SteadyText from './SteadyText.svelte';

  /** A list at the side for Ledger, a line at the top for the others. */
  interface Props {
    action?: Snippet;
  }
  const { action }: Props = $props();

  const areas = $derived(areasFor(session.isAdministrator));
  const mark = (isHere: boolean) => (isHere ? 'page' : undefined);
</script>

{#if look.design === 'ledger'}
  <header class="side">
    <b>Perigee</b>
    <nav aria-label={t('panel.navigation')}>
      {#each areas as area (area.path)}
        {@const isHere = isInArea(area, router.path)}
        <a href={area.path} aria-current={mark(isHere && area.sections.length === 0)}>
          <SteadyText text={t(area.name)} />
        </a>
        {#if area.sections.length > 0}
          <!-- All of them, so the areas below keep their place. -->
          <div class="sections" class:here={isHere}>
            {#each area.sections as section (section.path)}
              <a href={section.path} aria-current={mark(section.path === router.path)}>
                <SteadyText text={t(section.name)} />
              </a>
            {/each}
          </div>
        {/if}
      {/each}
    </nav>
    {#if tunnel.state}
      <dl>
        {#if tunnel.address}
          <dt>{t('panel.server.listeningOn')}</dt>
          <dd>{tunnel.address.host}<wbr />:{tunnel.address.port}</dd>
        {/if}
        <dt>{t('panel.server.vpn')}</dt>
        <dd>
          {t(tunnel.state.isRunning ? 'panel.server.running' : 'panel.server.down', {
            name: tunnel.state.name,
          })}
        </dd>
      </dl>
    {/if}
  </header>
{:else}
  <header class="top">
    <b>Perigee</b>
    <nav aria-label={t('panel.navigation')}>
      {#each areas as area (area.path)}
        <a href={area.path} aria-current={mark(isInArea(area, router.path))}>
          <SteadyText text={t(area.name)} />
        </a>
      {/each}
    </nav>
    {@render action?.()}
  </header>
{/if}

<style>
  a {
    color: var(--dim);
    text-decoration: none;
  }
  .top {
    position: relative;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 28px;
    padding: 16px 32px;
  }
  .top b {
    font-size: 20px;
    font-weight: var(--strong);
    /* As high as a button, which only some pages have here. */
    line-height: 44px;
  }
  .top nav {
    display: flex;
    flex: 1;
    flex-wrap: wrap;
    gap: 4px 24px;
  }
  .top a {
    padding: 10px 0;
  }
  .top a:is(:hover, [aria-current]) {
    color: var(--text);
  }
  .top a[aria-current] {
    font-weight: var(--medium);
  }

  .side {
    position: sticky;
    top: 0;
    display: flex;
    flex-direction: column;
    align-self: start;
    gap: 2px;
    height: 100vh;
    padding: 20px 12px;
    overflow-y: auto;
  }
  .side b {
    padding: 4px 12px 18px;
    font-size: 16px;
    font-weight: 600;
  }
  .side nav,
  .sections {
    display: grid;
    gap: 2px;
  }
  .side a {
    padding: 9px 12px;
    border-radius: 6px;
  }
  .sections a {
    padding-left: 26px;
  }
  .side a:hover {
    background: var(--soft);
    color: var(--text);
  }
  .side a[aria-current] {
    background: var(--text);
    color: var(--bg);
    font-weight: 500;
  }
  dl {
    display: grid;
    gap: 2px;
    margin: auto 0 0;
    padding: 12px;
  }
  dt {
    color: var(--dim);
    font-size: 13px;
  }
  dd {
    margin: 0 0 8px;
    font-weight: 500;
    font-variant-numeric: tabular-nums;
    overflow-wrap: anywhere;
  }

  @media (max-width: 800px) {
    .top {
      padding: 12px 16px;
    }
    .top nav {
      order: 3;
      flex-basis: 100%;
    }
    .top :global(.button) {
      margin-left: auto;
    }
    .side {
      position: static;
      flex-flow: row wrap;
      height: auto;
      padding: 8px;
    }
    .side b {
      padding: 9px 12px;
    }
    .side nav {
      display: flex;
      flex: 1;
      min-width: 0;
      flex-wrap: wrap;
    }
    .sections {
      display: none;
    }
    .sections.here {
      order: 1;
      display: flex;
      flex-basis: 100%;
      overflow-x: auto;
      /* Leaves room for the mark around a focused link. */
      padding: 5px;
      margin: -5px;
      scrollbar-width: none;
    }
    .sections a {
      flex: none;
      padding-left: 12px;
      white-space: nowrap;
    }
    dl {
      display: none;
    }
  }
</style>
