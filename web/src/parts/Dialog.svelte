<script lang="ts">
  import type { Snippet } from 'svelte';
  import { dialogs } from '../lib/dialogs.svelte.ts';
  import Messages from './Messages.svelte';

  interface Props {
    title: string;
    description?: string | undefined;
    children: Snippet;
    onclose: () => void;
  }
  const { title, description, children, onclose }: Props = $props();

  const id = $props.id();
  let dialog: HTMLDialogElement;
  let isGone = false;

  $effect(() => dialogs.open(id));
  $effect(() => {
    dialog.showModal();
    // Gives the focus back to where it was.
    return () => {
      isGone = true;
      dialog.close();
    };
  });
</script>

<dialog
  bind:this={dialog}
  aria-labelledby="{id}-title"
  aria-describedby={description ? `${id}-description` : undefined}
  onclose={() => {
    // Another dialog may have taken its place, which stays open.
    if (!isGone) onclose();
  }}
>
  <h1 id="{id}-title">{title}</h1>
  {#if description}<p class="dim" id="{id}-description">{description}</p>{/if}
  {@render children()}
  <Messages within={id} />
</dialog>

<style>
  dialog {
    width: min(440px, calc(100vw - 28px));
    max-height: calc(100vh - 28px);
    padding: 26px;
    border: 0;
    border-radius: var(--panel-corner);
    background: var(--panel);
    color: var(--text);
    box-shadow: 0 24px 70px #0007;
  }
  dialog[open] {
    display: grid;
    gap: 18px;
  }
  dialog::backdrop {
    background: #0009;
  }
  p {
    margin-top: -10px;
  }
  dialog :global(form) {
    display: grid;
    gap: 18px;
  }
  dialog :global(.actions) {
    justify-content: flex-end;
  }
</style>
