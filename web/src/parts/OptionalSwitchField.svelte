<script lang="ts">
  import { t } from '../lib/texts.svelte.ts';
  import Field from './Field.svelte';

  /** Not deciding leaves it to the program that reads the configuration. */
  interface Props {
    label: string;
    hint: string;
    value: boolean | null;
  }
  let { label, hint, value = $bindable() }: Props = $props();

  const CHOICES = [
    { value: null, name: 'clients.keys.preSharedKeyNone' },
    { value: true, name: 'clients.status.enabled' },
    { value: false, name: 'clients.status.disabled' },
  ] as const;
</script>

<Field {label} {hint}>
  {#snippet input(wiring)}
    <select {...wiring} bind:value>
      {#each CHOICES as choice (choice.value)}
        <option value={choice.value}>{t(choice.name)}</option>
      {/each}
    </select>
  {/snippet}
</Field>
