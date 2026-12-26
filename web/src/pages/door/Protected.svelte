<script lang="ts">
  import type { Snippet } from 'svelte';
  import { session } from '../../lib/session.svelte.ts';
  import { t } from '../../lib/texts.svelte.ts';
  import Door from './Door.svelte';

  /** Asks for passwords only if nobody on the way can read them. */
  interface Props {
    children: Snippet;
  }
  const { children }: Props = $props();

  // Browsers also trust this computer itself, for example through an SSH tunnel.
  const isUnprotected = $derived(!isSecureContext && session.information?.insecure === false);
</script>

{#if isUnprotected}
  <Door title={t('panel.insecure.title')}>
    <p>{t('auth.login.insecure')}</p>
    <p class="dim">{t('panel.insecure.advice')} <code>INSECURE=true</code></p>
  </Door>
{:else}
  {@render children()}
{/if}
