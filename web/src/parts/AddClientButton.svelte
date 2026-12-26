<script lang="ts">
  import { session } from '../lib/session.svelte.ts';
  import { t } from '../lib/texts.svelte.ts';
  import AddClientDialog from './AddClientDialog.svelte';

  let isOpen = $state(false);
</script>

{#if session.isAdministrator}
  <button type="button" class="button main add" onclick={() => (isOpen = true)}>
    {t('clients.list.newClient')}
  </button>
  {#if isOpen}<AddClientDialog onclose={() => (isOpen = false)} />{/if}
{/if}
