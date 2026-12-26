<script lang="ts">
  import type { Snippet } from 'svelte';

  /** What an input needs so that its label and explanations belong to it. */
  interface Wiring {
    id: string;
    'aria-describedby': string | undefined;
    'aria-invalid': true | undefined;
  }
  interface Props {
    label: string;
    hint?: string | undefined;
    problem?: string | undefined;
    input: Snippet<[Wiring]>;
  }
  const { label, hint, problem, input }: Props = $props();

  const id = $props.id();
  const explanations = $derived(
    [problem && `${id}-problem`, hint && `${id}-hint`].filter(Boolean).join(' '),
  );
</script>

<div class="field">
  <label for={id}>{label}</label>
  {@render input({
    id,
    'aria-describedby': explanations || undefined,
    'aria-invalid': problem ? true : undefined,
  })}
  {#if problem}<span class="problem" id="{id}-problem">{problem}</span>{/if}
  {#if hint}<small id="{id}-hint">{hint}</small>{/if}
</div>

<style>
  .field {
    display: grid;
    gap: 6px;
    min-width: 0;
  }
  label {
    font-weight: var(--medium);
  }
  small {
    color: var(--dim);
    font-size: 0.9em;
  }
  .problem {
    color: var(--danger);
    font-size: 0.92em;
  }
  .field :global(:is(input:not([type='checkbox']), select, textarea)) {
    width: 100%;
    min-width: 0;
    min-height: 44px;
    border: 1px solid var(--field);
    border-radius: var(--corner);
    background: var(--raise);
    padding: 0 13px;
  }
  :global([data-design='ledger']) .field :global(:is(input:not([type='checkbox']), select)) {
    min-height: 38px;
  }
  .field :global(textarea) {
    padding: 11px 13px;
    resize: vertical;
    font:
      14px/1.5 ui-monospace,
      Menlo,
      Consolas,
      monospace;
  }
  .field :global(input[type='file']) {
    padding: 9px 13px;
  }
  .field :global([aria-invalid='true']) {
    border: 2px solid var(--danger);
  }
  .field :global(:disabled) {
    color: var(--dim);
  }
</style>
