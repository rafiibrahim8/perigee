<script lang="ts">
  import type { Snippet } from 'svelte';
  import LookMenu from './LookMenu.svelte';

  /** Pages before someone is signed in. */
  interface Props {
    title: string;
    children: Snippet;
  }
  const { title, children }: Props = $props();
</script>

<svelte:head><title>{title} – Perigee</title></svelte:head>

<main id="content" tabindex="-1">
  <LookMenu />
  <div class="door">
    <h1>{title}</h1>
    {@render children()}
  </div>
</main>

<style>
  /* From the top, so the title stays where it is on pages of any length. */
  main {
    position: relative;
    display: grid;
    place-items: start center;
    min-height: 100vh;
    padding: max(76px, 18vh) 24px 24px;
  }
  main:focus {
    outline: none;
  }
  .door {
    display: grid;
    gap: 18px;
    width: min(420px, 100%);
  }
  :global(:is([data-design='orbit'], [data-design='ledger'])) .door {
    padding: 30px;
    border-radius: var(--panel-corner);
    background: var(--panel);
  }
  main :global(form) {
    display: grid;
    gap: 18px;
  }
  main :global(:is(form, .stack) .button) {
    width: 100%;
  }
  main :global(.stack) {
    display: grid;
    gap: 10px;
  }
</style>
