<script lang="ts">
  import { live } from '../lib/live.svelte.ts';
  import { look } from '../lib/look.svelte.ts';
  import { t } from '../lib/texts.svelte.ts';
  import { tunnel } from '../lib/tunnel.svelte.ts';

  // Browsers only download the design that someone chose.
  const DESIGNS = {
    orbit: () => import('../designs/orbit/Orbit.svelte'),
    ledger: () => import('../designs/ledger/Ledger.svelte'),
    tide: () => import('../designs/tide/Tide.svelte'),
  };

  $effect(() => live.watch());
  $effect(() => tunnel.watch());
</script>

<svelte:head><title>{t('clients.title')} – Perigee</title></svelte:head>

{#await DESIGNS[look.design]() then { default: Main }}
  <Main />
{/await}
