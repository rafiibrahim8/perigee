<script lang="ts">
  import { devicePixelRatio } from 'svelte/reactivity/window';
  import { paint } from '../lib/qr-code.ts';
  import { t } from '../lib/texts.svelte.ts';
  import Notice from './Notice.svelte';

  interface Props {
    /** Absent while they are on their way. */
    squares: boolean[][] | undefined;
    isTooLong?: boolean;
    label: string;
  }
  const { squares, isTooLong = false, label }: Props = $props();

  let canvas = $state<HTMLCanvasElement>();
  let room = $state(0);

  $effect(() => {
    if (!canvas || !squares || room === 0) return;
    const density = devicePixelRatio.current ?? 1;
    paint(canvas, squares, room * density);
    canvas.style.width = `${canvas.width / density}px`;
  });
</script>

{#if isTooLong}
  <Notice>{t('panel.qr.tooLong')}</Notice>
{:else}
  <!-- As large as the code from the start, so nothing moves once it is there. -->
  <div
    bind:clientWidth={room}
    role={squares ? 'img' : undefined}
    aria-label={squares ? label : undefined}
  >
    {#if squares}
      <canvas bind:this={canvas}></canvas>
    {:else}
      <p class="pending" role="status">{t('common.loading')}</p>
    {/if}
  </div>
{/if}

<style>
  div {
    display: grid;
    place-items: center;
    width: min(340px, 100%);
    aspect-ratio: 1;
    margin: 0 auto;
    overflow: hidden;
    border-radius: 12px;
    background: #fff;
    color: #000;
  }
  canvas {
    display: block;
    image-rendering: pixelated;
  }
</style>
