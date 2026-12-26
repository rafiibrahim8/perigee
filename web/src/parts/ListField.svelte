<script lang="ts">
  import { untrack } from 'svelte';
  import { areEqual, listFrom, textFrom } from '../lib/input.ts';
  import Field from './Field.svelte';

  interface Props {
    label: string;
    hint?: string | undefined;
    problem?: string | undefined;
    placeholder?: string;
    value: string[] | null;
    /** Offers to leave the list to this other setting. */
    fallback?: string;
    disabled?: boolean;
  }
  let {
    label,
    hint,
    problem,
    placeholder,
    value = $bindable(),
    fallback,
    disabled = false,
  }: Props = $props();

  let text = $state(untrack(() => textFrom(value)));

  // Typing a comma must not be undone, so only other changes replace the text.
  $effect.pre(() => {
    if (!areEqual(listFrom(untrack(() => text)), value ?? [])) text = textFrom(value);
  });

  function save(typed: string) {
    text = typed;
    value = listFrom(typed);
  }
</script>

<div class="list">
  <Field {label} {hint} {problem}>
    {#snippet input(wiring)}
      <input
        {...wiring}
        {placeholder}
        disabled={disabled || (fallback !== undefined && value === null)}
        autocomplete="off"
        spellcheck="false"
        bind:value={() => text, save}
      />
    {/snippet}
  </Field>
  {#if fallback !== undefined}
    <label>
      <input
        type="checkbox"
        {disabled}
        bind:checked={() => value === null, (isLeft) => (value = isLeft ? null : listFrom(text))}
      />{fallback}
    </label>
  {/if}
</div>

<style>
  .list {
    display: grid;
    gap: 8px;
    min-width: 0;
  }
  .list > label {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .list > label input {
    width: 18px;
    height: 18px;
    accent-color: var(--link);
  }
</style>
