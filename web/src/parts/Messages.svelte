<script lang="ts">
  import { dialogs } from '../lib/dialogs.svelte.ts';
  import { messages } from '../lib/messages.svelte.ts';
  import { t } from '../lib/texts.svelte.ts';

  interface Props {
    /** The dialog that contains this. */
    within?: string;
  }
  const { within }: Props = $props();

  const shown = $derived(dialogs.top === within ? messages.shown : []);
</script>

<div
  class="messages"
  popover="manual"
  aria-live="polite"
  {@attach (element: HTMLElement) => {
    if (shown.length === 0) return;
    element.showPopover();
    return () => element.hidePopover();
  }}
>
  {#each shown as message (message.id)}
    <p class:problem={message.isProblem} role={message.isProblem ? 'alert' : 'status'}>
      <span>{message.text}</span>
      <button
        type="button"
        aria-label={t('panel.close')}
        onclick={() => messages.dismiss(message.id)}
      >
        ×
      </button>
    </p>
  {/each}
</div>

<style>
  .messages {
    position: fixed;
    inset: 16px 16px auto auto;
    width: min(400px, calc(100vw - 32px));
    margin: 0;
    padding: 0;
    border: 0;
    background: none;
    overflow: visible;
  }
  .messages:popover-open {
    display: grid;
    gap: 8px;
  }
  p {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 6px 6px 16px;
    border-radius: var(--corner);
    background: var(--text);
    color: var(--bg);
    box-shadow: 0 10px 30px #0005;
  }
  .problem {
    background: var(--danger-bg);
    color: #fff;
  }
  span {
    flex: 1;
    overflow-wrap: anywhere;
  }
  button {
    width: 36px;
    height: 36px;
    border: 0;
    background: none;
    font-size: 22px;
    line-height: 1;
  }
  button:focus-visible {
    outline-color: currentColor;
  }
</style>
