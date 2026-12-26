<script lang="ts">
  import { fromLocalInput, toLocalInput } from '../lib/format.ts';
  import Field from './Field.svelte';

  interface Props {
    label: string;
    hint?: string | undefined;
    problem?: string | undefined;
    value: string | null;
    disabled?: boolean;
  }
  let { label, hint, problem, value = $bindable(), disabled = false }: Props = $props();

  /** The server refuses it and explains why, like any other wrong entry. */
  const INCOMPLETE = 'incomplete';

  let field = $state<HTMLInputElement>();

  const shown = () => (value === null ? '' : toLocalInput(value));

  // Browsers report half a date as an empty one, which would mean "never".
  function read(): void {
    if (!field) return;
    value = field.validity.badInput ? INCOMPLETE : fromLocalInput(field.value);
  }

  // Not every browser tells about half a date while it is typed. Complete ones
  // stay as they are, because the field does not show their seconds.
  function readIfIncomplete(): void {
    if (field?.validity.badInput || value === INCOMPLETE) read();
  }

  // Half a date is still visible after its value was replaced.
  $effect(() => {
    if (value === null && field?.validity.badInput) field.value = '';
  });
</script>

<Field {label} {hint} {problem}>
  {#snippet input(wiring)}
    <input
      {...wiring}
      {disabled}
      type="datetime-local"
      max="9999-12-31T23:59"
      bind:this={field}
      bind:value={shown, read}
      onblur={readIfIncomplete}
    />
  {/snippet}
</Field>
