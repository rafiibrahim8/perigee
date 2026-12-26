<script lang="ts">
  import type { HTMLInputAttributes } from 'svelte/elements';
  import Field from './Field.svelte';

  interface Props extends Omit<HTMLInputAttributes, 'value'> {
    label: string;
    hint?: string | undefined;
    problem?: string | undefined;
    value: string | null;
    /** An empty field means that nothing is set. */
    nullable?: boolean;
  }
  let {
    label,
    hint,
    problem,
    value = $bindable(),
    nullable = false,
    ...attributes
  }: Props = $props();

  const save = (text: string) => (value = nullable && text === '' ? null : text);
</script>

<Field {label} {hint} {problem}>
  {#snippet input(wiring)}
    <input {...attributes} {...wiring} bind:value={() => value ?? '', save} />
  {/snippet}
</Field>
