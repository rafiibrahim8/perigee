<script lang="ts">
  import { prefersReducedMotion } from 'svelte/motion';
  import { PAUSE, live } from '../../lib/live.svelte.ts';
  import { look } from '../../lib/look.svelte.ts';
  import { t } from '../../lib/texts.svelte.ts';
  import { REMEMBERED_SPEEDS } from '../../lib/traffic.ts';
  import type { Band } from './bands.ts';

  interface Props {
    bands: readonly Band[];
    highlighted: number | undefined;
  }
  const { bands, highlighted }: Props = $props();

  /** Little traffic stays small instead of filling the picture. */
  const CALM = 100_000;
  /** Leaves room for the texts above. */
  const HIGHEST_WAVE = 0.47;

  let canvas: HTMLCanvasElement;
  let highest = CALM;

  $effect(() => {
    // Everything that changes the picture without a new measurement.
    void [bands, highlighted, look.design, look.isDark];
    if (prefersReducedMotion.current) {
      const observer = new ResizeObserver(() => draw(1));
      observer.observe(canvas);
      return () => observer.disconnect();
    }
    let frame = requestAnimationFrame(function move() {
      draw(Math.min(1, (performance.now() - live.measuredAt) / PAUSE));
      frame = requestAnimationFrame(move);
    });
    return () => cancelAnimationFrame(frame);
  });

  /** `progress` tells how much of the newest measurement has moved in. */
  function draw(progress: number) {
    const brush = canvas.getContext('2d');
    if (!brush) return;
    const { clientWidth: width, clientHeight: height } = canvas;
    fit(brush, width, height);
    const colors = getComputedStyle(canvas);
    const levels = Array<number>(REMEMBERED_SPEEDS).fill(0);
    const tops = bands.map(({ speeds }) => {
      const start = REMEMBERED_SPEEDS - speeds.length;
      return levels.map(
        (_, step) => (levels[step] = (levels[step] ?? 0) + (speeds[step - start] ?? 0)),
      );
    });
    const known = Math.max(0, ...bands.map(({ speeds }) => speeds.length));
    // Until enough is known, less of it fills the whole width.
    const span = Math.min(Math.max(known + progress - 2, 1), REMEMBERED_SPEEDS - 2);
    const wanted = Math.max(CALM, ...levels);
    highest = prefersReducedMotion.current ? wanted : highest + (wanted - highest) * 0.05;
    const x = (step: number) => (1 - (REMEMBERED_SPEEDS - 2 + progress - step) / span) * width;
    const y = (level: number) => height - (level / highest) * HIGHEST_WAVE * height;
    let floor = Array<number>(REMEMBERED_SPEEDS).fill(0);
    bands.forEach(({ id, tone }, index) => {
      const top = tops[index] ?? floor;
      brush.beginPath();
      brush.moveTo(x(0), y(floor[0] ?? 0));
      follow(
        brush,
        top.map((level, step) => [x(step), y(level)]),
      );
      brush.lineTo(x(REMEMBERED_SPEEDS - 1), y(floor.at(-1) ?? 0));
      follow(brush, floor.map((level, step) => [x(step), y(level)] as const).toReversed());
      brush.closePath();
      brush.globalAlpha = highlighted === undefined || highlighted === id ? 1 : 0.25;
      brush.fillStyle = colors.getPropertyValue(tone).trim();
      brush.fill();
      floor = top;
    });
  }

  function fit(brush: CanvasRenderingContext2D, width: number, height: number) {
    const density = devicePixelRatio || 1;
    const size = [Math.round(width * density), Math.round(height * density)] as const;
    if (canvas.width !== size[0] || canvas.height !== size[1]) [canvas.width, canvas.height] = size;
    brush.setTransform(density, 0, 0, density, 0, 0);
    brush.clearRect(0, 0, width, height);
  }

  /** Rounds the corners between measurements, like waves. */
  function follow(brush: CanvasRenderingContext2D, points: readonly (readonly [number, number])[]) {
    points.forEach(([x, y], index) => {
      const [nextX, nextY] = points[index + 1] ?? [x, y];
      if (index === 0) brush.lineTo(x, y);
      brush.quadraticCurveTo(x, y, (x + nextX) / 2, (y + nextY) / 2);
    });
    const [x, y] = points.at(-1) ?? [0, 0];
    brush.lineTo(x, y);
  }
</script>

<div role="img" aria-label={t('panel.tide.picture')}><canvas bind:this={canvas}></canvas></div>

<style>
  div,
  canvas {
    position: absolute;
    inset: 0;
    display: block;
    width: 100%;
    height: 100%;
  }
</style>
