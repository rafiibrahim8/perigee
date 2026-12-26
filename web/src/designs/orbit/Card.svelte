<script lang="ts">
  import type { Snippet } from 'svelte';
  import { speed } from '../../lib/format.ts';
  import { t } from '../../lib/texts.svelte.ts';

  /** The server and clients fill the same card, so nothing moves in between. */
  interface Props {
    name: string;
    status: string;
    download: number;
    upload: number;
    facts: readonly (readonly [string, string])[];
    control?: Snippet;
    actions: Snippet;
  }
  const { name, status, download, upload, facts, control, actions }: Props = $props();
</script>

<div class="head">
  <div>
    <h2 title={name} aria-live="polite">{name}</h2>
    <p>{status}</p>
  </div>
  {@render control?.()}
</div>
<div class="speeds">
  <div>{t('clients.traffic.download')}<b>{speed(download)}</b></div>
  <div>{t('clients.traffic.upload')}<b>{speed(upload)}</b></div>
</div>
<dl>
  {#each facts as [term, value] (term)}
    <dt>{term}</dt>
    <dd title={value}>{value}</dd>
  {/each}
</dl>
<div class="choices">{@render actions()}</div>

<style>
  .head {
    display: flex;
    justify-content: space-between;
    gap: 16px;
  }
  .head > div {
    min-width: 0;
  }
  h2 {
    overflow: hidden;
    font-size: 28px;
    line-height: 1.15;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  p {
    margin-top: 4px;
    color: var(--dim);
  }
  .speeds {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 12px;
  }
  .speeds div {
    padding: 14px 12px;
    border-radius: var(--corner);
    background: #e2dbfa;
    color: #4a4170;
    font-size: 14px;
  }
  :global([data-theme='light']) .speeds div {
    background: #ede8fd;
  }
  b {
    display: block;
    color: var(--text);
    font-size: 20px;
    font-weight: 800;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  dl {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr);
    gap: 10px 20px;
    margin: 0;
  }
  dt {
    color: var(--dim);
  }
  dd {
    margin: 0;
    overflow: hidden;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    text-align: right;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .choices {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 10px 12px;
    /* Two rows of buttons, even for people who may do less. */
    min-height: 98px;
    align-content: start;
  }
  /* Some languages need two lines, which fit as well. */
  .choices :global(.button) {
    padding-inline: 10px;
    hyphens: auto;
    line-height: 1.2;
    overflow-wrap: anywhere;
    text-align: center;
    white-space: normal;
  }
  .choices :global(.main) {
    grid-column: 1 / -1;
  }
</style>
