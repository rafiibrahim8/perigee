<script lang="ts">
  import AddClientButton from '../../parts/AddClientButton.svelte';
  import ClientList from '../../parts/list/ClientList.svelte';
  import Navigation from '../../parts/Navigation.svelte';
  import TunnelNotice from '../../parts/TunnelNotice.svelte';
</script>

<div class="frame">
  <Navigation />
  <main id="content" tabindex="-1">
    <div class="notices"><TunnelNotice /></div>
    <ClientList>
      {#snippet action()}<AddClientButton />{/snippet}
    </ClientList>
  </main>
</div>

<style>
  .frame {
    display: grid;
    grid-template-columns: 200px minmax(0, 1fr);
    min-height: 100vh;
  }
  main {
    display: flex;
    flex-direction: column;
    min-width: 0;
    margin: 8px 8px 8px 0;
    border-radius: 10px;
    background: var(--panel);
  }
  main:focus {
    outline: none;
  }
  .notices:not(:empty) {
    padding: 14px 20px 0;
  }
  @media (max-width: 800px) {
    .frame {
      grid-template-columns: minmax(0, 1fr);
      grid-template-rows: auto 1fr;
    }
    main {
      margin: 0;
      border-radius: 0;
    }
  }
</style>
