<script lang="ts">
  import { router } from '../../lib/router.svelte.ts';
  import Protected from './Protected.svelte';
  import SetupAccount from './SetupAccount.svelte';
  import SetupAddress from './SetupAddress.svelte';
  import SetupImport from './SetupImport.svelte';
</script>

<Protected>
  {#if router.path === '/setup/3' || router.path === '/setup/migrate'}
    <SetupImport />
  {:else if router.path === '/setup/4'}
    <SetupAddress />
  {:else}
    <SetupAccount />
  {/if}
</Protected>
