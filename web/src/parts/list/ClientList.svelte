<script lang="ts">
  import type { Snippet } from 'svelte';
  import { clientList, PAGE_SIZES } from '../../lib/client-list.svelte.ts';
  import { EXPIRIES, STATUSES } from '../../lib/client-query.ts';
  import { live } from '../../lib/live.svelte.ts';
  import { t } from '../../lib/texts.svelte.ts';
  import SteadyText from '../SteadyText.svelte';
  import BulkBar from './BulkBar.svelte';
  import ClientTable from './ClientTable.svelte';

  /** Everything about finding, sorting and changing clients. */
  interface Props {
    before?: Snippet;
    action?: Snippet;
  }
  const { before, action }: Props = $props();

  let search: HTMLInputElement;
  const list = clientList;
  const first = $derived((list.page - 1) * list.pageSize + 1);
  const last = $derived(first + list.shown.length - 1);

  function focusSearch(event: KeyboardEvent) {
    const isTyping = (event.target as Element).matches('input, select, textarea, dialog *');
    if (event.key !== '/' || isTyping || event.ctrlKey || event.metaKey) return;
    event.preventDefault();
    search.focus();
  }
</script>

<svelte:window onkeydown={focusSearch} />

<div class="bar">
  <h1>{t('clients.title')}</h1>
  {@render before?.()}
  <div class="search">
    <input
      bind:this={search}
      type="search"
      placeholder={t('clients.list.search')}
      aria-label={t('clients.list.search')}
      aria-keyshortcuts="/"
      bind:value={list.query.search}
    />
    <kbd aria-hidden="true">/</kbd>
  </div>
  <div class="statuses" role="group" aria-label={t('clients.filters.status.label')}>
    {#each STATUSES as status (status)}
      <button
        type="button"
        aria-pressed={list.query.status === status}
        onclick={() => (list.query.status = status)}
      >
        <SteadyText text={t(`clients.filters.status.options.${status}`)} />
      </button>
    {/each}
  </div>
  <select aria-label={t('clients.filters.expiry.label')} bind:value={list.query.expiry}>
    {#each EXPIRIES as expiry (expiry)}
      <option value={expiry}>{t(`clients.filters.expiry.options.${expiry}`)}</option>
    {/each}
  </select>
  {@render action?.()}
</div>

<div class="content">
  {#if list.fitting.length > 0}
    <ClientTable />
  {:else if !live.hasLoaded}
    <p class="empty" role="status">{t('common.loading')}</p>
  {:else if list.isFiltered}
    <div class="empty" role="status">
      <p>{t('clients.list.noResults')}</p>
      <button type="button" class="button" onclick={() => list.clearFilters()}>
        {t('clients.filters.clear')}
      </button>
    </div>
  {:else}
    <p class="empty" role="status">{t('clients.list.empty')}</p>
  {/if}
</div>

<div class="foot">
  <span role="status">
    {#if list.shown.length > 0}
      {t('clients.pagination.range', { start: first, end: last, total: list.fitting.length })}
    {/if}
  </span>
  {#if list.pageCount > 1}
    <nav aria-label={t('clients.pagination.label')}>
      <button
        type="button"
        class="button"
        disabled={list.page === 1}
        onclick={() => list.goTo(list.page - 1)}
      >
        {t('clients.pagination.previous')}
      </button>
      <span>{t('clients.pagination.pageOf', { page: list.page, total: list.pageCount })}</span>
      <button
        type="button"
        class="button"
        disabled={list.page === list.pageCount}
        onclick={() => list.goTo(list.page + 1)}
      >
        {t('clients.pagination.next')}
      </button>
    </nav>
  {/if}
  <label>
    {t('clients.pagination.perPage')}
    <select bind:value={list.pageSize}>
      {#each PAGE_SIZES as size (size)}<option value={size}>{size}</option>{/each}
    </select>
  </label>
</div>

<BulkBar />

<style>
  .bar,
  .foot {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 10px;
    padding: 14px 20px;
  }
  h1 {
    margin-right: 8px;
  }
  .search {
    position: relative;
    flex: 1 1 220px;
    max-width: 380px;
  }
  .search input {
    width: 100%;
    height: 38px;
    padding: 0 40px 0 12px;
    border: 1px solid var(--field);
    border-radius: var(--corner);
    background: var(--raise);
  }
  .search input::-webkit-search-cancel-button {
    display: none;
  }
  kbd {
    position: absolute;
    top: 8px;
    right: 9px;
    padding: 2px 7px;
    border: 1px solid var(--line);
    border-radius: 4px;
    color: var(--dim);
    font: 500 12px var(--font);
    pointer-events: none;
  }
  .statuses {
    display: inline-flex;
    flex-wrap: wrap;
    padding: 3px;
    border-radius: var(--button-corner);
    background: var(--soft);
  }
  :global([data-design='ledger']) .statuses {
    background: var(--bg);
  }
  .statuses button {
    padding: 7px 12px;
    border: 0;
    border-radius: 5px;
    background: none;
    color: var(--dim);
  }
  .statuses button[aria-pressed='true'] {
    background: var(--panel);
    color: var(--text);
    font-weight: var(--medium);
  }
  :global([data-design='tide']) .statuses button[aria-pressed='true'] {
    background: var(--raise);
  }
  select {
    height: 38px;
    padding: 0 10px;
    border: 1px solid var(--field);
    border-radius: var(--corner);
    background: var(--raise);
  }
  .bar :global(.add) {
    margin-left: auto;
  }
  .content {
    flex: 1;
    min-width: 0;
  }
  .empty {
    padding: 48px 20px;
    color: var(--dim);
    text-align: center;
  }
  .empty .button {
    margin-top: 14px;
  }
  .foot {
    gap: 10px 18px;
    justify-content: space-between;
    padding-block: 12px;
    color: var(--dim);
  }
  .foot :is(nav, label) {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  @media (max-width: 800px) {
    .bar :global(.add) {
      margin: 0;
    }
  }
</style>
