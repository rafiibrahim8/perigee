<script lang="ts">
  import { speed, timeAgo } from '../lib/format.ts';
  import { t } from '../lib/texts.svelte.ts';
  import { REMEMBERED_SPEEDS } from '../lib/traffic.ts';

  /** The last two minutes of one direction. The arrow keys show earlier moments. */
  interface Props {
    name: string;
    speeds: readonly number[];
  }
  const { name, speeds }: Props = $props();

  const LAST = REMEMBERED_SPEEDS - 1;
  const SECONDS_PER_STEP = 2;
  const [WIDTH, HEIGHT] = [300, 96];

  let chosen = $state<number>();

  const values = $derived([...Array(REMEMBERED_SPEEDS - speeds.length).fill(0), ...speeds]);
  const highest = $derived(Math.max(...values, 1));
  const line = $derived(
    values.map((value, step) => `${step ? 'L' : 'M'}${x(step)} ${y(value)}`).join(''),
  );
  const shown = $derived(speed(values[chosen ?? LAST] ?? 0));
  const moment = $derived.by(() => {
    if (chosen === undefined || chosen === LAST) return undefined;
    const now = Date.now();
    return timeAgo(new Date(now - (LAST - chosen) * SECONDS_PER_STEP * 1000).toISOString(), now);
  });

  const x = (step: number) => ((step / LAST) * WIDTH).toFixed(1);
  const y = (value: number) => (HEIGHT - (value / highest / 1.1) * HEIGHT).toFixed(1);
  const choose = (step: number) => (chosen = Math.max(0, Math.min(LAST, step)));

  function point(event: PointerEvent & { currentTarget: SVGSVGElement }) {
    const box = event.currentTarget.getBoundingClientRect();
    choose(Math.round(((event.clientX - box.left) / box.width) * LAST));
  }

  function step(event: KeyboardEvent) {
    const change = { ArrowLeft: -1, ArrowRight: 1 }[event.key];
    if (!change) return;
    event.preventDefault();
    choose((chosen ?? LAST) + change);
  }

  const release = () => (chosen = undefined);
</script>

<figure>
  <figcaption>
    <span>{moment ? `${name}, ${moment}` : name}</span>
    <strong>{shown}</strong>
  </figcaption>
  <svg
    viewBox="0 0 {WIDTH} {HEIGHT}"
    preserveAspectRatio="none"
    role="slider"
    tabindex="0"
    aria-label={name}
    aria-valuemin={0}
    aria-valuemax={LAST}
    aria-valuenow={chosen ?? LAST}
    aria-valuetext={moment ? `${shown}, ${moment}` : shown}
    onpointermove={point}
    onpointerleave={release}
    onblur={release}
    onkeydown={step}
  >
    <line x1="0" x2={WIDTH} y1={HEIGHT} y2={HEIGHT} />
    <path class="area" d="{line}L{WIDTH} {HEIGHT}L0 {HEIGHT}Z" />
    <path d={line} />
    {#if chosen !== undefined}
      <line class="chosen" x1={x(chosen)} x2={x(chosen)} y1="0" y2={HEIGHT} />
    {/if}
  </svg>
  <small>
    <span>{t('panel.traffic.start')}</span>
    <span>{t('panel.traffic.now')}</span>
  </small>
</figure>

<style>
  figcaption {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    color: var(--dim);
  }
  strong {
    color: var(--text);
    font-size: 1.25em;
    font-weight: var(--strong);
    font-variant-numeric: tabular-nums;
  }
  svg {
    display: block;
    width: 100%;
    height: 96px;
    margin-top: 6px;
    overflow: visible;
  }
  path {
    fill: none;
    stroke: var(--link);
    stroke-width: 2;
    stroke-linejoin: round;
    vector-effect: non-scaling-stroke;
  }
  .area {
    fill: var(--link);
    stroke: none;
    opacity: 0.12;
  }
  line {
    stroke: var(--line);
    vector-effect: non-scaling-stroke;
  }
  .chosen {
    stroke: var(--field);
  }
  small {
    display: flex;
    justify-content: space-between;
    margin-top: 4px;
    color: var(--dim);
  }
</style>
