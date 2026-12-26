<script lang="ts">
  import { numberFrom } from '../lib/input.ts';
  import Field from './Field.svelte';

  interface Props {
    label: string;
    hint?: string | undefined;
    problem?: string | undefined;
    placeholder?: string;
    value: number | null;
    disabled?: boolean;
  }
  let {
    label,
    hint,
    problem,
    placeholder,
    value = $bindable(),
    disabled = false,
  }: Props = $props();

  const shown = () => String(value ?? '');
</script>

<Field {label} {hint} {problem}>
  {#snippet input(wiring)}
    <input
      {...wiring}
      {placeholder}
      {disabled}
      inputmode="numeric"
      autocomplete="off"
      bind:value={shown, (text) => (value = numberFrom(text))}
    />
  {/snippet}
</Field>
