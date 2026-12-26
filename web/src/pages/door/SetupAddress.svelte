<script lang="ts">
  import { ask, read } from '../../lib/api.ts';
  import { Draft } from '../../lib/draft.svelte.ts';
  import { session } from '../../lib/session.svelte.ts';
  import { t } from '../../lib/texts.svelte.ts';
  import type { Suggestion } from '../../lib/types.ts';
  import NumberField from '../../parts/NumberField.svelte';
  import TextField from '../../parts/TextField.svelte';
  import Door from './Door.svelte';
  import DoorForm from './DoorForm.svelte';

  const WIREGUARD_PORT = 51820;

  const id = $props.id();
  const draft = new Draft({ host: '', port: WIREGUARD_PORT as number | null });
  let suggestions = $state.raw<Suggestion[]>([]);

  $effect(() => {
    // Only a help, so nobody has to wait for it.
    read<Suggestion[]>('/api/setup/4')
      .then((found) => (suggestions = found))
      .catch((error: unknown) => session.hasEnded(error));
  });

  async function finish() {
    await ask('POST', '/api/setup/4', $state.snapshot(draft.now));
    location.replace('/');
  }
</script>

<Door title={t('panel.setup.address')}>
  <p class="dim">{t('panel.setup.step', { step: 3, total: 3 })}</p>
  <DoorForm needsSession answer={t('panel.setup.finish')} action={() => draft.submit(finish)}>
    <TextField
      label={t('clients.fields.address.label')}
      hint={t('setup.hostDescription')}
      problem={draft.problemOf('host')}
      list="{id}-found"
      autocapitalize="none"
      required
      bind:value={draft.now.host}
    />
    <datalist id="{id}-found">
      {#each suggestions as { value, label } (value)}<option {value}>{label}</option>{/each}
    </datalist>
    <NumberField
      label={t('wireguard.fields.port')}
      hint={t('setup.portDescription')}
      problem={draft.problemOf('port')}
      bind:value={draft.now.port}
    />
  </DoorForm>
</Door>
