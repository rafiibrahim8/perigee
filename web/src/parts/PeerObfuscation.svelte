<script lang="ts">
  import type { Draft } from '../lib/draft.svelte.ts';
  import { JUNK, PACKETS, RANGES } from '../lib/obfuscation.ts';
  import { t } from '../lib/texts.svelte.ts';
  import type { PeerObfuscation } from '../lib/types.ts';
  import NumberField from './NumberField.svelte';
  import OptionalSwitchField from './OptionalSwitchField.svelte';
  import TextField from './TextField.svelte';

  interface Props {
    draft: Draft<PeerObfuscation>;
  }
  const { draft }: Props = $props();
</script>

<div class="row">
  {#each JUNK as name (name)}
    <NumberField
      label={t(`wireguard.obfuscation.${name}.label`)}
      hint={t(`wireguard.obfuscation.${name}.description`)}
      problem={draft.problemOf(name)}
      bind:value={draft.now[name]}
    />
  {/each}
</div>
<p class="dim">* {t('wireguard.obfuscation.mtuNote')}</p>
<div class="row">
  {#each PACKETS as name (name)}
    <TextField
      label={t(`wireguard.obfuscation.${name}.label`)}
      hint={t(`wireguard.obfuscation.${name}.description`)}
      problem={draft.problemOf(name)}
      nullable
      spellcheck="false"
      bind:value={draft.now[name]}
    />
  {/each}
</div>
<p class="dim">{t('wireguard.obfuscation.rangeNote')}</p>
<div class="row">
  {#each RANGES as name (name)}
    <TextField
      label={t(`wireguard.obfuscation.${name}.label`)}
      hint={t(`wireguard.obfuscation.${name}.description`)}
      problem={draft.problemOf(name)}
      nullable
      bind:value={draft.now[name]}
    />
  {/each}
</div>
<OptionalSwitchField
  label={t('wireguard.obfuscation.disableCookies.label')}
  hint={t('wireguard.obfuscation.disableCookies.description')}
  bind:value={draft.now.disableCookies}
/>
