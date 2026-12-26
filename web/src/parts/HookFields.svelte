<script lang="ts">
  import type { Draft } from '../lib/draft.svelte.ts';
  import { t } from '../lib/texts.svelte.ts';
  import type { Hooks } from '../lib/types.ts';
  import TextArea from './TextArea.svelte';

  interface Props {
    draft: Draft<Hooks>;
    rows?: number;
    disabled?: boolean;
  }
  const { draft, rows = 2, disabled = false }: Props = $props();

  const HOOKS = ['preUp', 'postUp', 'preDown', 'postDown'] as const;
</script>

{#each HOOKS as name (name)}
  <TextArea
    label={t(`wireguard.hooks.${name}`)}
    problem={draft.problemOf(name)}
    {rows}
    {disabled}
    bind:value={draft.now[name]}
  />
{/each}
