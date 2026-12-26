<script lang="ts">
  import { act } from '../../lib/act.ts';
  import { clientList } from '../../lib/client-list.svelte.ts';
  import { type SortKey, statusOf } from '../../lib/client-query.ts';
  import { allowClient, downloadAddress, pageOf } from '../../lib/clients.ts';
  import { day, dayAndTime, size, speed, timeAgo } from '../../lib/format.ts';
  import { downloadOf, uploadOf } from '../../lib/live.svelte.ts';
  import { session } from '../../lib/session.svelte.ts';
  import { type TextKey, t } from '../../lib/texts.svelte.ts';
  import QrDialog from '../QrDialog.svelte';
  import Switch from '../Switch.svelte';

  const COLUMNS: { key: SortKey; name: TextKey; isNumber?: boolean }[] = [
    { key: 'name', name: 'clients.fields.name.label' },
    { key: 'status', name: 'clients.filters.status.label' },
    { key: 'address', name: 'clients.fields.address.label' },
    { key: 'handshake', name: 'panel.client.lastHandshake' },
    { key: 'download', name: 'clients.traffic.download', isNumber: true },
    { key: 'upload', name: 'clients.traffic.upload', isNumber: true },
    { key: 'total', name: 'panel.traffic.total', isNumber: true },
    { key: 'expiry', name: 'clients.fields.expiresAt.label' },
    { key: 'created', name: 'panel.client.created' },
  ];

  const list = clientList;
  let shownInQr = $state.raw<{ id: number; name: string }>();

  function directionOf(key: SortKey) {
    if (list.query.sortBy !== key) return undefined;
    return list.query.isDescending ? 'descending' : 'ascending';
  }
</script>

<div class="scroll" role="region" aria-label={t('clients.title')} tabindex="-1">
  <table>
    <thead>
      <tr>
        <th scope="col" class="choice">
          <input
            type="checkbox"
            aria-label={t('clients.bulk.selectPage')}
            checked={list.isPageChosen}
            onchange={(event) =>
              list.choose(
                list.shown.map((client) => client.id),
                event.currentTarget.checked,
              )}
          />
        </th>
        {#each COLUMNS as { key, name, isNumber } (key)}
          <th scope="col" class:number={isNumber} aria-sort={directionOf(key)}>
            <button type="button" onclick={() => list.sort(key)}>{t(name)}</button>
          </th>
        {/each}
        <th scope="col"><span class="spoken">{t('common.form.actions')}</span></th>
      </tr>
    </thead>
    <tbody>
      {#each list.shown as client (client.id)}
        {@const status = statusOf(client)}
        <tr class:chosen={list.isChosen(client.id)}>
          <td>
            <input
              type="checkbox"
              aria-label={t('clients.bulk.selectClient', { name: client.name })}
              checked={list.isChosen(client.id)}
              onchange={(event) => list.choose([client.id], event.currentTarget.checked)}
            />
          </td>
          <td class="name"><span title={client.name}>{client.name}</span></td>
          <td>
            <div class="state">
              {#if session.isAdministrator}
                <Switch
                  label="{t('clients.status.enabled')}: {client.name}"
                  isSmall
                  isOn={client.enabled}
                  onchange={(isOn) => void act(() => allowClient(client.id, isOn))}
                />
              {/if}
              <span class="status {status}"><i></i>{t(`clients.status.${status}`)}</span>
            </div>
          </td>
          <td>{client.ipv4Address}</td>
          <td class:dim={!client.latestHandshakeAt}>
            {client.latestHandshakeAt ? timeAgo(client.latestHandshakeAt) : t('panel.never')}
          </td>
          <td class="number" class:dim={!client.isConnected}>{speed(downloadOf(client))}</td>
          <td class="number" class:dim={!client.isConnected}>{speed(uploadOf(client))}</td>
          <td class="number">{size((client.transferRx ?? 0) + (client.transferTx ?? 0))}</td>
          <td class:dim={!client.expiresAt}>
            {client.expiresAt ? dayAndTime(client.expiresAt) : t('panel.never')}
          </td>
          <td>{day(client.createdAt)}</td>
          <td>
            <div class="row-actions">
              {#if client.hasPrivateKey}
                <button type="button" onclick={() => (shownInQr = client)}>
                  {t('panel.qr.short')}<span class="spoken"> {client.name}</span>
                </button>
              {/if}
              <a href={downloadAddress(client.id)} download>
                {t('panel.download')}<span class="spoken"> {client.name}</span>
              </a>
              <a href={pageOf(client.id)} aria-label={t('clients.edit', { name: client.name })}>
                {t('panel.edit')}
              </a>
            </div>
          </td>
        </tr>
      {/each}
    </tbody>
  </table>
</div>

{#if shownInQr}<QrDialog client={shownInQr} onclose={() => (shownInQr = undefined)} />{/if}

<style>
  .state {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .scroll {
    /* Keeps the spoken texts inside of what scrolls. */
    position: relative;
    overflow-x: auto;
  }
  table {
    width: 100%;
    min-width: 1080px;
    border-collapse: separate;
    border-spacing: 0;
    font-variant-numeric: tabular-nums;
  }
  th {
    position: relative;
    padding: 0;
    border-block: 1px solid var(--line);
    background: color-mix(in srgb, var(--bg) 40%, var(--panel));
    font-weight: 500;
    text-align: left;
    white-space: nowrap;
  }
  th button {
    width: 100%;
    padding: 10px;
    border: 0;
    background: none;
    color: var(--dim);
    font-weight: 500;
    text-align: inherit;
  }
  th button:focus-visible {
    outline-offset: -3px;
  }
  th button:hover,
  th[aria-sort] button {
    color: var(--text);
  }
  th[aria-sort] button::after {
    display: inline-block;
    margin-left: 6px;
    border: 4px solid transparent;
    border-top-width: 0;
    border-bottom: 5px solid var(--link);
    vertical-align: 2px;
    content: '';
  }
  th[aria-sort='descending'] button::after {
    rotate: 180deg;
  }
  .choice {
    width: 44px;
  }
  td {
    height: 50px;
    padding: 0 10px;
    border-bottom: 1px solid var(--line);
    white-space: nowrap;
  }
  :global([data-design='tide']) td {
    height: 56px;
  }
  td:last-child {
    padding-right: 20px;
  }
  /* What people come for stays in view while the rest scrolls below it. */
  @media (min-width: 801px) {
    :is(td, th):last-child {
      position: sticky;
      right: 0;
      z-index: 1;
    }
    td:last-child {
      background: var(--panel);
    }
  }
  .number {
    text-align: right;
  }
  /* Room for every speed, so the columns stay where they are. */
  .number button {
    min-width: calc(6em + 20px);
  }
  tbody tr:hover td {
    background: color-mix(in srgb, var(--bg) 40%, var(--panel));
  }
  tr.chosen td,
  tr.chosen:hover td {
    background: var(--soft);
  }
  .name {
    font-weight: var(--medium);
  }
  .name span {
    display: block;
    max-width: 240px;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .status {
    display: inline-flex;
    align-items: center;
    gap: 8px;
  }
  .status i {
    width: 9px;
    height: 9px;
    border: 2px solid var(--field);
    border-radius: 50%;
  }
  .status.online i {
    border-color: var(--link);
    background: var(--link);
  }
  .status.disabled i {
    height: 2px;
    border: 0;
    border-radius: 1px;
    background: var(--field);
  }
  input {
    display: block;
    width: 17px;
    height: 17px;
    margin: auto;
    accent-color: var(--link);
  }
  .row-actions {
    display: flex;
    justify-content: flex-end;
    gap: 2px;
  }
  .row-actions > * {
    padding: 7px 8px;
    border: 1px solid transparent;
    border-radius: 6px;
    background: none;
    color: var(--link);
    font-weight: 500;
    text-decoration: none;
  }
  .row-actions > :hover {
    border-color: var(--field);
    background: var(--panel);
  }
</style>
