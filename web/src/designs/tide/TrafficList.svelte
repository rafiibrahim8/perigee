<script lang="ts">
  import { statusOf } from '../../lib/client-query.ts';
  import { pageOf } from '../../lib/clients.ts';
  import { speed, timeAgo } from '../../lib/format.ts';
  import { type LiveClient, downloadOf, live, uploadOf } from '../../lib/live.svelte.ts';
  import { t } from '../../lib/texts.svelte.ts';
  import { type Band, SHARED_TONE } from './bands.ts';

  interface Props {
    bands: readonly Band[];
    highlighted: number | undefined;
    highlight: (id: number | undefined) => void;
    showAll: () => void;
  }
  const { bands, highlighted, highlight, showAll }: Props = $props();

  const MOST = 40;

  const toneOf = (id: number) => bands.find((band) => band.id === id)?.tone;
  /** Not by speed, or else they would change places all the time. */
  const rankOf = (client: LiveClient) =>
    toneOf(client.id) ? 0 : client.isConnected ? 1 : client.enabled ? 2 : 3;
  const clients = $derived(
    live.clients.toSorted((first, second) => rankOf(first) - rankOf(second)).slice(0, MOST),
  );

  function describe(client: LiveClient): string {
    if (client.isConnected) return client.ipv4Address;
    const status = t(`clients.status.${statusOf(client)}`);
    return client.latestHandshakeAt ? `${status}, ${timeAgo(client.latestHandshakeAt)}` : status;
  }
  const choose = (id: number) => highlight(toneOf(id) ? id : undefined);
</script>

{#if live.hasLoaded && live.clients.length === 0}
  <p class="empty">{t('clients.list.empty')}</p>
{/if}
<ul class:dimmed={highlighted !== undefined}>
  {#each clients as client (client.id)}
    <li
      class:highlighted={client.id === highlighted}
      onpointerenter={() => choose(client.id)}
      onpointerleave={() => highlight(undefined)}
      onfocusin={() => choose(client.id)}
      onfocusout={() => highlight(undefined)}
    >
      <i style:background="var({toneOf(client.id) ?? SHARED_TONE})"></i>
      <div class="who">
        <h2 title={client.name}>{client.name}</h2>
        <p>{describe(client)}</p>
      </div>
      <div class="speed">
        <span>{t('clients.traffic.download')}</span>{speed(downloadOf(client))}
      </div>
      <div class="speed upload">
        <span>{t('clients.traffic.upload')}</span>{speed(uploadOf(client))}
      </div>
      <a href={pageOf(client.id)} aria-label={t('clients.edit', { name: client.name })}>
        {t('panel.edit')}
      </a>
    </li>
  {/each}
</ul>
{#if live.clients.length > MOST}
  <div class="more">
    <button type="button" class="button" onclick={showAll}>
      {t('panel.tide.showAll', { count: live.clients.length })}
    </button>
  </div>
{/if}

<style>
  ul {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(560px, 100%), 1fr));
    column-gap: 56px;
    padding: 10px 32px 36px;
    list-style: none;
  }
  li {
    display: grid;
    grid-template-columns: 14px minmax(0, 1fr) 96px 96px auto;
    align-items: center;
    gap: 16px;
    min-height: 68px;
    padding: 8px 0;
    border-bottom: 1px solid var(--line);
  }
  i {
    width: 14px;
    height: 36px;
    border-radius: 4px;
    transition: opacity 0.15s;
  }
  /* Like their waves. The texts stay readable. */
  .dimmed li:not(.highlighted) i {
    opacity: 0.25;
  }
  .who {
    min-width: 0;
  }
  h2 {
    overflow: hidden;
    font-size: 18px;
    font-weight: 700;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  p {
    color: var(--dim);
    font-size: 14px;
  }
  .speed {
    font-size: 15px;
    font-variant-numeric: tabular-nums;
    text-align: right;
    white-space: nowrap;
  }
  .speed span {
    display: block;
    color: var(--dim);
    font-size: 13px;
  }
  a {
    display: inline-flex;
    align-items: center;
    height: 44px;
    padding: 0 14px;
    border: 1px solid var(--field);
    border-radius: 8px;
    color: var(--text);
    text-decoration: none;
  }
  a:hover {
    background: var(--soft);
  }
  .more,
  .empty {
    padding: 0 32px 36px;
  }
  .empty {
    padding-top: 24px;
  }
  @media (max-width: 600px) {
    ul,
    .more,
    .empty {
      padding-inline: 16px;
    }
    li {
      grid-template-columns: 14px minmax(0, 1fr) auto auto;
      gap: 10px;
    }
    .upload {
      display: none;
    }
  }
</style>
