<script lang="ts">
  import Field from './Field.svelte';

  interface Props {
    label: string;
    problem?: string | undefined;
    value: string;
    rows?: number;
    disabled?: boolean;
  }
  let { label, problem, value = $bindable(), rows = 2, disabled = false }: Props = $props();
</script>

<Field {label} {problem}>
  {#snippet input(wiring)}
    <textarea {...wiring} {rows} {disabled} spellcheck="false" bind:value></textarea>
  {/snippet}
</Field>
