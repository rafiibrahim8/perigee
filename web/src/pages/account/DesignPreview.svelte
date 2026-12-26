<script lang="ts">
  import { type Design, look } from '../../lib/look.svelte.ts';

  /** A small sketch, so that nobody has to download the other designs. */
  interface Props {
    design: Design;
  }
  const { design }: Props = $props();

  const ROWS = [34, 46, 58, 70, 82];
</script>

<!-- Carries the colours of its own design. -->
<div data-design={design} data-theme={look.isDark ? 'dark' : 'light'}>
  <svg viewBox="0 0 160 100" aria-hidden="true">
    {#if design === 'orbit'}
      <circle class="soft" cx="62" cy="52" r="42" />
      <circle class="ring" cx="62" cy="52" r="28" />
      <circle class="ring" cx="62" cy="52" r="15" />
      <circle class="text" cx="62" cy="52" r="6" />
      <circle class="link" cx="84" cy="35" r="4" />
      <circle class="link" cx="41" cy="66" r="4" />
      <circle class="field" cx="92" cy="80" r="4" />
      <rect class="text" x="112" y="26" width="38" height="50" rx="4" />
    {:else if design === 'ledger'}
      <rect class="panel" x="30" y="4" width="126" height="92" rx="4" />
      <rect class="text" x="5" y="12" width="20" height="6" rx="2" />
      <rect class="field" x="5" y="24" width="16" height="4" rx="2" />
      <rect class="link" x="128" y="11" width="22" height="9" rx="2" />
      {#each ROWS as y (y)}
        <rect class="line" x="38" {y} width="110" height="1" />
        <rect class="text" x="38" y={y - 6} width="26" height="3" />
        <rect class="field" x="76" y={y - 6} width="18" height="3" />
        <rect class="field" x="112" y={y - 6} width="34" height="3" />
      {/each}
    {:else}
      <path class="link" d="M0 62C30 40 50 70 84 46S136 40 160 50V76H0Z" />
      <path class="field" d="M0 70C34 56 60 78 92 62S140 60 160 64V76H0Z" />
      <rect class="text" x="10" y="14" width="66" height="13" rx="2" />
      <rect class="line" x="10" y="84" width="64" height="4" rx="2" />
      <rect class="line" x="86" y="84" width="64" height="4" rx="2" />
    {/if}
  </svg>
</div>

<style>
  div {
    overflow: hidden;
    border-radius: 6px;
    background: var(--bg);
  }
  svg {
    display: block;
    width: 100%;
  }
  .soft {
    fill: var(--soft);
  }
  .ring {
    fill: none;
    stroke: var(--field);
  }
  .text {
    fill: var(--text);
  }
  .link {
    fill: var(--link);
  }
  .field {
    fill: var(--field);
  }
  .panel {
    fill: var(--panel);
  }
  .line {
    fill: var(--line);
  }
</style>
