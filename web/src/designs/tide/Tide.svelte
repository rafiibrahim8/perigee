<script lang="ts">
  import { saveChoice, savedChoice } from '../../lib/cookies.ts';
  import { speed } from '../../lib/format.ts';
  import { live, trafficOf } from '../../lib/live.svelte.ts';
  import { t } from '../../lib/texts.svelte.ts';
  import AddClientButton from '../../parts/AddClientButton.svelte';
  import ClientList from '../../parts/list/ClientList.svelte';
  import Navigation from '../../parts/Navigation.svelte';
  import SteadyText from '../../parts/SteadyText.svelte';
  import TunnelNotice from '../../parts/TunnelNotice.svelte';
  import { Bands } from './bands.ts';
  import Sea from './Sea.svelte';
  import TrafficList from './TrafficList.svelte';

  const VIEWS = ['traffic', 'list'] as const;
  const COOKIE = 'tide_view';

  let view = $state(savedChoice(COOKIE, VIEWS) ?? 'traffic');
  let highlighted = $state<number>();

  const memory = new Bands();
  const bands = $derived(memory.choose(live.clients));
  const total = $derived(live.clients.reduce((sum, client) => sum + trafficOf(client), 0));

  function show(chosen: (typeof VIEWS)[number]) {
    saveChoice(COOKIE, (view = chosen));
  }
</script>

{#snippet add()}<AddClientButton />{/snippet}
{#snippet views()}
  <div class="views" role="group" aria-label={t('panel.tide.view')}>
    {#each VIEWS as name (name)}
      <button type="button" aria-pressed={view === name} onclick={() => show(name)}>
        <SteadyText text={t(name === 'traffic' ? 'panel.traffic.title' : 'panel.tide.list')} />
      </button>
    {/each}
  </div>
{/snippet}

<div class="tide">
  {#if view === 'list'}
    <Navigation action={add} />
    <main id="content" tabindex="-1" class="list">
      <div class="notices"><TunnelNotice /></div>
      <ClientList before={views} />
    </main>
  {:else}
    <main id="content" tabindex="-1">
      <div class="sea">
        <Sea {bands} {highlighted} />
        <Navigation action={add} />
        <div class="total">
          <h1>{speed(total)}</h1>
          <p>{t('panel.tide.total')}</p>
        </div>
      </div>
      <div class="between">
        <TunnelNotice />
        {@render views()}
      </div>
      <TrafficList
        {bands}
        {highlighted}
        highlight={(id) => (highlighted = id)}
        showAll={() => show('list')}
      />
    </main>
  {/if}
</div>

<style>
  :global([data-theme='dark']) .tide {
    --wave-1: #3fb8af;
    --wave-2: #f6dda8;
    --wave-3: #ff8e72;
    --wave-4: #9ccbff;
    --wave-rest: #3a6670;
  }
  :global([data-theme='light']) .tide {
    --wave-1: #0b7f79;
    --wave-2: #e3a32e;
    --wave-3: #e0532f;
    --wave-4: #3f74d1;
    --wave-rest: #9dbdbe;
  }
  main:focus {
    outline: none;
  }
  .sea {
    position: relative;
    height: min(56vh, 520px);
    min-height: 380px;
  }
  .total {
    position: relative;
    padding: 8px 32px;
    pointer-events: none;
  }
  h1 {
    font-size: clamp(38px, 5.4vw, 72px);
    font-weight: 500;
    line-height: 1;
    letter-spacing: -0.035em;
    font-variant-numeric: tabular-nums;
  }
  .total p {
    margin-top: 10px;
    color: var(--dim);
  }
  .between {
    padding: 18px 32px 0;
  }
  .views {
    display: inline-flex;
    padding: 3px;
    border-radius: var(--button-corner);
    background: var(--soft);
  }
  .views button {
    padding: 8px 16px;
    border: 0;
    border-radius: 5px;
    background: none;
    color: var(--dim);
  }
  .views button[aria-pressed='true'] {
    background: var(--raise);
    color: var(--text);
    font-weight: var(--medium);
  }
  .list {
    margin: 0 12px 24px;
  }
  .notices:not(:empty) {
    padding: 0 20px;
  }
  @media (max-width: 800px) {
    .total,
    .between {
      padding-inline: 16px;
    }
    .list {
      margin: 0;
    }
  }
</style>
