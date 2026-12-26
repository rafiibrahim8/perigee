<script lang="ts">
  import { type LiveClient, live, trafficOf } from '../../lib/live.svelte.ts';
  import { t } from '../../lib/texts.svelte.ts';
  import { Arrangement, type Place, type Scale } from './arrangement.ts';

  interface Props {
    selected: readonly number[];
    select: (ids: readonly number[]) => void;
  }
  const { selected, select }: Props = $props();

  const RINGS = [
    { radius: 47, tone: '--ring-1' },
    { radius: 38, tone: '--ring-2' },
    { radius: 28, tone: '--ring-3' },
    { radius: 18, tone: '--ring-4' },
  ];
  const ringNames = $derived([
    { y: 24.5, name: t('panel.orbit.minutes') },
    { y: 14.5, name: t('panel.orbit.day') },
    { y: 5.2, name: t('panel.orbit.older') },
  ]);
  const [PHONE, NARROW] = [{ letter: 6.6, height: 40, longestName: 14 }, 520];
  const LARGE = { letter: 7.8, height: 48, longestName: 18 };

  let width = $state(720);
  const scale = $derived.by<Scale>(() => {
    const room = width < NARROW ? PHONE : LARGE;
    const percent = 100 / Math.max(width, 1);
    return { ...room, letter: room.letter * percent, height: room.height * percent };
  });

  const arrangement = new Arrangement();
  const byId = $derived(new Map(live.clients.map((client) => [client.id, client])));
  const places = $derived.by(() => {
    const now = Date.now();
    const orbiters = live.clients.map(({ id, name, latestHandshakeAt }) => ({
      id,
      name,
      secondsSinceHandshake: latestHandshakeAt
        ? (now - Date.parse(latestHandshakeAt)) / 1000
        : undefined,
    }));
    return arrangement.arrange(orbiters, scale, ringNames).map(describe);
  });

  function describe(place: Place) {
    const clients = place.ids
      .map((id) => byId.get(id))
      .filter((client): client is LiveClient => client !== undefined);
    const traffic = clients.reduce((sum, client) => sum + trafficOf(client), 0);
    const name =
      clients.length === 1
        ? (clients[0]?.name ?? '')
        : t('panel.orbit.group', { count: clients.length });
    return {
      ...place,
      name,
      count: clients.length,
      isConnected: clients.some((client) => client.isConnected),
      isOff: clients.every((client) => !client.enabled),
      thickness: 0.25 + Math.log10(Math.max(1, traffic / 50_000)) * 0.32,
    };
  }

  const isSelected = (ids: readonly number[]) =>
    ids.length === 1 ? selected.length === 1 && selected[0] === ids[0] : isSameGroup(ids);
  const isSameGroup = (ids: readonly number[]) =>
    selected.length > 1 && selected.some((id) => ids.includes(id));
</script>

<div class="map" bind:clientWidth={width}>
  <svg viewBox="0 0 100 100" aria-hidden="true">
    {#each RINGS as { radius, tone } (radius)}
      <circle cx="50" cy="50" r={radius} style:fill="var({tone})" />
    {/each}
    {#each places as { ids, x, y, isConnected, thickness } (ids[0])}
      {#if isConnected}
        <line class="flow" x1="50" y1="50" x2={x} y2={y} stroke-width={thickness} />
      {/if}
    {/each}
  </svg>
  {#each ringNames as { y, name } (y)}
    <span class="ring" style:top="{y}%">{name}</span>
  {/each}
  <button
    type="button"
    class="server"
    aria-pressed={selected.length === 0}
    onclick={() => select([])}
  >
    {t('panel.server.title')}
  </button>
  {#each places as place (place.ids[0])}
    <button
      type="button"
      class="client"
      class:above={place.y < 50}
      class:connected={place.isConnected}
      class:off={place.isOff}
      style:left="{place.x}%"
      style:top="{place.y}%"
      title={place.name}
      aria-pressed={isSelected(place.ids)}
      onclick={() => select(place.ids)}
    >
      <i>{place.count > 1 ? place.count : ''}</i><span>{place.name}</span>
    </button>
  {/each}
</div>

<style>
  :global([data-theme='dark']) .map {
    --ring-1: #211a40;
    --ring-2: #2a2150;
    --ring-3: #362a66;
    --ring-4: #44357e;
    --sun: #f4f1ff;
    --on-sun: #1a1433;
    --dot: #bfe3ff;
    --idle: #8f84bd;
    --ring-text: #cfc8ec;
  }
  :global([data-theme='light']) .map {
    --ring-1: #e2dafa;
    --ring-2: #d3c8f5;
    --ring-3: #c1b3ee;
    --ring-4: #ab9ae4;
    --sun: #1a1433;
    --on-sun: #fff;
    --dot: #2b3fd0;
    --idle: #665896;
    --ring-text: #40366a;
  }
  .map {
    position: relative;
    width: 100%;
    min-width: min(100%, 520px);
    max-width: min(720px, calc(100vh - 210px));
    aspect-ratio: 1;
    margin: 0 auto;
  }
  svg {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
  }
  .flow {
    stroke: var(--dot);
    stroke-dasharray: 1 0.87;
    animation: flow 1.6s linear infinite;
  }
  @keyframes flow {
    to {
      stroke-dashoffset: -5.61;
    }
  }
  .ring {
    position: absolute;
    left: 50%;
    transform: translate(-50%, -50%);
    color: var(--ring-text);
    font-size: 13px;
    white-space: nowrap;
  }
  .server {
    position: absolute;
    top: 43.6%;
    left: 43.6%;
    width: 12.8%;
    height: 12.8%;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: var(--sun);
    color: var(--on-sun);
    font-size: 15px;
    font-weight: 800;
    transition: box-shadow 0.15s;
  }
  .server[aria-pressed='true'] {
    box-shadow:
      0 0 0 4px var(--ring-4),
      0 0 0 8px var(--link);
  }
  .client {
    position: absolute;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 5px;
    min-height: 44px;
    padding: 4px 8px;
    border: 0;
    background: none;
    color: var(--text);
    font-size: 14px;
    font-weight: 700;
    transform: translate(-50%, -14px);
    transition:
      top 0.6s,
      left 0.6s;
  }
  .client.above {
    flex-direction: column-reverse;
    transform: translate(-50%, calc(-100% + 14px));
  }
  .client span {
    max-width: 140px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .client i {
    display: grid;
    flex: none;
    place-items: center;
    width: 20px;
    height: 20px;
    border-radius: 50%;
    background: var(--idle);
    color: var(--bg);
    font-size: 11px;
    font-style: normal;
    font-weight: 800;
    transition: box-shadow 0.15s;
  }
  /* The lines of others may pass behind it. */
  .client.connected span {
    padding: 0 6px;
    border-radius: 6px;
    background: color-mix(in srgb, var(--ring-3) 90%, transparent);
  }
  .client.connected i {
    background: var(--dot);
  }
  .client.off {
    color: var(--ring-text);
  }
  .client.off i {
    border: 3px solid var(--idle);
    background: none;
    color: var(--text);
  }
  .client[aria-pressed='true'] i {
    box-shadow:
      0 0 0 4px var(--bg),
      0 0 0 8px var(--link);
  }
  @media (max-width: 600px) {
    .map {
      min-width: 0;
      max-width: none;
    }
    .client {
      padding: 4px 2px;
      font-size: 12px;
    }
    .client span {
      max-width: 92px;
    }
    .client i {
      width: 16px;
      height: 16px;
      font-size: 9px;
    }
    .server,
    .ring {
      font-size: 11px;
    }
  }
</style>
