<script lang="ts">
  import { act } from '../lib/act.ts';
  import { THEMES, type Theme, look } from '../lib/look.svelte.ts';
  import { LANGUAGES, nameOfLanguage, t, texts } from '../lib/texts.svelte.ts';
  import Field from './Field.svelte';
</script>

<div class="row">
  <Field label={t('panel.look.theme')}>
    {#snippet input(wiring)}
      <select {...wiring} bind:value={() => look.theme, (theme: Theme) => look.choose({ theme })}>
        {#each THEMES as theme (theme)}
          <option value={theme}>{t(`common.theme.${theme}`)}</option>
        {/each}
      </select>
    {/snippet}
  </Field>
  <Field label={t('common.selectLanguage')}>
    {#snippet input(wiring)}
      <select
        {...wiring}
        bind:value={() => texts.language, (code) => void act(() => texts.choose(code))}
      >
        {#each LANGUAGES as code (code)}
          <option value={code} lang={code}>{nameOfLanguage(code)}</option>
        {/each}
      </select>
    {/snippet}
  </Field>
</div>
