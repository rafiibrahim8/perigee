<script lang="ts">
  import type { Snippet } from 'svelte';
  import Switch from './Switch.svelte';

  interface Props {
    label: string;
    value: boolean;
    disabled?: boolean;
    children?: Snippet;
  }
  let { label, value = $bindable(), disabled = false, children }: Props = $props();
</script>

<div class="setting">
  <div>
    <strong>{label}</strong>
    {#if children}<p>{@render children()}</p>{/if}
  </div>
  <Switch {label} {disabled} isOn={value} onchange={(isOn) => (value = isOn)} />
</div>

<style>
  .setting {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 16px;
  }
  p {
    max-width: 56ch;
    color: var(--dim);
  }
</style>
