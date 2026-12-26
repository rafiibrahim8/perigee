<script lang="ts">
  import { statusOf } from '../../lib/client-query.ts';
  import type { LiveClient } from '../../lib/live.svelte.ts';
  import { t } from '../../lib/texts.svelte.ts';

  /** Clients that share a place, because the map has no room for all names. */
  interface Props {
    clients: readonly LiveClient[];
    select: (id: number) => void;
  }
  const { clients, select }: Props = $props();
</script>

<div>
  <h2 aria-live="polite">{t('panel.orbit.group', { count: clients.length })}</h2>
  <p>{t('panel.orbit.groupHint')}</p>
</div>
<ul>
  {#each clients as client (client.id)}
    <li>
      <button type="button" onclick={() => select(client.id)}>
        <span>{client.name}</span>
        <small>{t(`clients.status.${statusOf(client)}`)}</small>
      </button>
    </li>
  {/each}
</ul>

<style>
  h2 {
    font-size: 28px;
    line-height: 1.15;
  }
  p {
    margin-top: 4px;
    color: var(--dim);
  }
  ul {
    max-height: 330px;
    padding: 4px;
    list-style: none;
    overflow-y: auto;
  }
  button {
    display: flex;
    justify-content: space-between;
    gap: 12px;
    width: 100%;
    min-height: 44px;
    padding: 0 12px;
    border: 0;
    border-radius: var(--corner);
    background: none;
    align-items: center;
    font-weight: var(--medium);
    text-align: left;
  }
  button:hover {
    background: var(--soft);
  }
  span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  small {
    flex: none;
    color: var(--dim);
  }
</style>
