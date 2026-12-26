<script lang="ts">
  import { ask } from '../../lib/api.ts';
  import { router } from '../../lib/router.svelte.ts';
  import { t } from '../../lib/texts.svelte.ts';
  import Field from '../../parts/Field.svelte';
  import Door from './Door.svelte';
  import DoorForm from './DoorForm.svelte';

  let files = $state<FileList>();

  async function restore() {
    const file = await files?.[0]?.text();
    await ask('POST', '/api/setup/migrate', { file });
    location.replace('/');
  }
</script>

<Door title={t('setup.existingSetup')}>
  <p class="dim">{t('panel.setup.step', { step: 2, total: 3 })}</p>
  <p class="dim">{t('setup.setupMigrationDescription')}</p>
  <DoorForm needsSession answer={t('panel.setup.restore')} action={restore}>
    <Field label={t('setup.migration')} hint={t('panel.setup.fileHint')}>
      {#snippet input(wiring)}
        <input {...wiring} type="file" accept=".json,application/json" required bind:files />
      {/snippet}
    </Field>
  </DoorForm>
  <div class="stack">
    <button type="button" class="button" onclick={() => router.replace('/setup/4')}>
      {t('panel.setup.startFresh')}
    </button>
  </div>
</Door>
