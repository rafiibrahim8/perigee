<script lang="ts">
  import type { Snippet } from 'svelte';
  import { look } from '../lib/look.svelte.ts';
  import { router } from '../lib/router.svelte.ts';
  import type { Section } from '../lib/sections.ts';
  import { t } from '../lib/texts.svelte.ts';
  import { tunnel } from '../lib/tunnel.svelte.ts';
  import Navigation from './Navigation.svelte';
  import SteadyText from './SteadyText.svelte';
  import TunnelNotice from './TunnelNotice.svelte';

  /** Everything except for the main screens of the designs. */
  interface Props {
    title: string;
    /** Absent until it is known. */
    description: string | undefined;
    /** Own pages next to this one. */
    sections?: readonly Section[];
    /** Places on this page, by the name of their element. */
    places?: readonly { id: string; name: string }[];
    label: string;
    actions?: Snippet;
    children: Snippet;
  }
  const {
    title,
    description,
    sections = [],
    places = [],
    label,
    actions,
    children,
  }: Props = $props();

  // Ledger already lists the sections at the side.
  const hasSections = $derived(places.length > 0 || look.design !== 'ledger');
  let place = $state<string>();

  $effect(() => tunnel.watch());
  $effect(() => {
    const observer = new IntersectionObserver(
      (entries) => {
        const seen = entries.find((entry) => entry.isIntersecting);
        if (seen) place = seen.target.id;
      },
      { rootMargin: '-10% 0px -70%' },
    );
    for (const { id } of places) {
      const element = document.getElementById(id);
      if (element) observer.observe(element);
    }
    return () => observer.disconnect();
  });
</script>

<svelte:head><title>{title} – Perigee</title></svelte:head>

<div class="frame">
  <Navigation />
  <main id="content" tabindex="-1">
    <div class="inner">
      <div class="head">
        <div>
          <h1>{title}</h1>
          <p>{description}</p>
        </div>
        <div class="actions">{@render actions?.()}</div>
      </div>
      <TunnelNotice />
      <div class="columns" class:one={!hasSections}>
        {#if hasSections}
          <nav aria-label={label}>
            {#each sections as section (section.path)}
              <a
                href={section.path}
                aria-current={section.path === router.path ? 'page' : undefined}
              >
                <SteadyText text={t(section.name)} />
              </a>
            {/each}
            {#each places as { id, name } (id)}
              <a href="#{id}" aria-current={id === place ? 'true' : undefined}>
                <SteadyText text={name} />
              </a>
            {/each}
          </nav>
        {/if}
        <div class="sheet">{@render children()}</div>
      </div>
    </div>
  </main>
</div>

<style>
  :global([data-design='ledger']) .frame {
    display: grid;
    grid-template-columns: 200px minmax(0, 1fr);
    min-height: 100vh;
  }
  :global([data-design='ledger']) main {
    min-width: 0;
    margin: 8px 8px 8px 0;
    border-radius: 10px;
    background: var(--panel);
  }
  main:focus {
    outline: none;
  }
  .inner {
    max-width: 1080px;
    margin: 0 auto;
    padding: 20px 32px 120px;
  }
  :global([data-design='ledger']) .inner {
    margin: 0;
    padding-top: 18px;
  }
  .head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    min-height: 78px;
    padding-bottom: 18px;
  }
  .head p {
    min-height: 1.45em;
    margin-top: 4px;
    color: var(--dim);
  }
  .columns {
    display: grid;
    grid-template-columns: 190px minmax(0, 1fr);
    gap: 40px;
  }
  .columns.one {
    grid-template-columns: minmax(0, 1fr);
  }
  nav {
    position: sticky;
    /* Its place before scrolling, so it never moves. */
    top: 174px;
    display: flex;
    flex-direction: column;
    align-self: start;
    gap: 2px;
  }
  nav a {
    padding: 10px 14px;
    border-radius: var(--button-corner);
    color: var(--dim);
    text-decoration: none;
  }
  nav a:is(:hover, [aria-current]) {
    background: var(--soft);
    color: var(--text);
  }
  nav a[aria-current] {
    font-weight: var(--medium);
  }
  :global([data-design='ledger']) nav {
    top: 104px;
  }
  @media (max-width: 800px) {
    .head > div:first-child {
      flex-basis: 100%;
    }
    :global([data-design='ledger']) .frame {
      grid-template-columns: minmax(0, 1fr);
      grid-template-rows: auto 1fr;
    }
    :global([data-design='ledger']) main {
      margin: 0;
      border-radius: 0;
    }
    .inner {
      padding: 14px 16px 140px;
    }
    .columns {
      grid-template-columns: minmax(0, 1fr);
      gap: 18px;
    }
    nav {
      position: static;
      flex-direction: row;
      overflow-x: auto;
      /* Leaves room for the mark around a focused link. */
      padding: 4px;
      margin: -4px;
      scrollbar-width: none;
    }
    nav a {
      flex: none;
      white-space: nowrap;
    }
  }
</style>
