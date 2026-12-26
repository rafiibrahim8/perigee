<script lang="ts">
  import { untrack } from 'svelte';
  import { act } from '../../lib/act.ts';
  import { Draft } from '../../lib/draft.svelte.ts';
  import { t } from '../../lib/texts.svelte.ts';
  import Dialog from '../../parts/Dialog.svelte';
  import FormActions from '../../parts/FormActions.svelte';
  import TextField from '../../parts/TextField.svelte';

  /** For devices that made their own keys. */
  interface Props {
    name: string;
    kind: 'useDeviceKey' | 'replacePublicKey';
    current: string;
    action: (publicKey: string) => Promise<unknown>;
    onclose: () => void;
  }
  const { name, kind, current, action, onclose }: Props = $props();

  // Whoever moves the key to the device stays connected with the same one.
  const suggested = untrack(() => (kind === 'useDeviceKey' ? current : ''));
  const draft = new Draft({ publicKey: suggested });

  async function save() {
    const isDone = await act(
      () => draft.submit(() => action(draft.now.publicKey)),
      t('clients.keys.updated'),
    );
    if (isDone) onclose();
  }
</script>

<Dialog
  title={t(`clients.keys.actions.${kind}.label`)}
  description={t(`clients.keys.actions.${kind}.description`, { name })}
  {onclose}
>
  <form onsubmit={(event) => event.preventDefault()}>
    <TextField
      label={t('clients.keys.publicKey')}
      problem={draft.problemOf('publicKey')}
      autocomplete="off"
      spellcheck="false"
      required
      bind:value={draft.now.publicKey}
    />
    <FormActions answer={t(`clients.keys.actions.${kind}.label`)} action={save} {onclose} />
  </form>
</Dialog>
