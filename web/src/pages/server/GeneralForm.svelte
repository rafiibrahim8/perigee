<script lang="ts">
  import { untrack } from 'svelte';
  import { ask, read } from '../../lib/api.ts';
  import { Draft } from '../../lib/draft.svelte.ts';
  import { UNITS, type Unit, secondsOf, unitOf } from '../../lib/duration.ts';
  import { t } from '../../lib/texts.svelte.ts';
  import type { GeneralSettings } from '../../lib/types.ts';
  import About from '../../parts/About.svelte';
  import Field from '../../parts/Field.svelte';
  import NumberField from '../../parts/NumberField.svelte';
  import SaveBar from '../../parts/SaveBar.svelte';
  import SwitchField from '../../parts/SwitchField.svelte';
  import TextField from '../../parts/TextField.svelte';

  const GENERAL = '/api/admin/general';

  interface Props {
    saved: GeneralSettings;
  }
  const { saved }: Props = $props();

  const draft = new Draft(untrack(() => saved));
  let unit = $state(untrack(() => unitOf(saved.sessionTimeout)));

  const shownTimeout = () => {
    const seconds = draft.now.sessionTimeout;
    return typeof seconds === 'number' ? seconds / UNITS[unit] : seconds;
  };
  const saveTimeout = (count: number | null) => {
    draft.now.sessionTimeout =
      typeof count === 'number' ? secondsOf(count, unit) : (count as unknown as number);
  };
  function changeUnit(next: Unit) {
    const count = shownTimeout();
    unit = next;
    saveTimeout(count);
  }

  const save = () =>
    draft.save(
      () => read<GeneralSettings>(GENERAL),
      (settings) => ask('POST', GENERAL, settings),
    );
</script>

<section class="group">
  <h2>{t('auth.login.signIn')}</h2>
  <div class="timeout">
    <NumberField
      label={t('admin.general.sessionTimeout.label')}
      hint={t('panel.server.timeoutHint')}
      problem={draft.problemOf('sessionTimeout')}
      bind:value={shownTimeout, saveTimeout}
    />
    <Field label={t('panel.server.unit')}>
      {#snippet input(wiring)}
        <select {...wiring} bind:value={() => unit, changeUnit}>
          {#each Object.keys(UNITS) as name (name)}
            <option value={name}>{t(`panel.units.${name as Unit}`)}</option>
          {/each}
        </select>
      {/snippet}
    </Field>
  </div>
</section>

<section class="group">
  <h2>{t('admin.general.metrics')}</h2>
  <SwitchField label={t('admin.general.prometheus.label')} bind:value={draft.now.metricsPrometheus}>
    <code>/metrics/prometheus</code>
  </SwitchField>
  <SwitchField label={t('admin.general.json.label')} bind:value={draft.now.metricsJson}>
    <code>/metrics/json</code>
  </SwitchField>
  <TextField
    label={t('admin.general.metricsPassword.label')}
    hint={t('panel.server.metricsPasswordHint')}
    problem={draft.problemOf('metricsPassword')}
    nullable
    type="password"
    autocomplete="new-password"
    bind:value={draft.now.metricsPassword}
  />
</section>

<About />

<SaveBar {draft} {save} />

<style>
  .timeout {
    display: grid;
    grid-template-columns: minmax(0, 220px) minmax(0, 140px);
    gap: 8px;
    align-items: start;
  }
</style>
