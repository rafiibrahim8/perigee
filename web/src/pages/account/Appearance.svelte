<script lang="ts">
  import { DESIGNS, look } from '../../lib/look.svelte.ts';
  import { t } from '../../lib/texts.svelte.ts';
  import LookFields from '../../parts/LookFields.svelte';
  import DesignPreview from './DesignPreview.svelte';

  const NAMES = { orbit: 'Orbit', ledger: 'Ledger', tide: 'Tide' };
</script>

<section class="group">
  <h2 id="design">{t('panel.look.design')}</h2>
  <p>{t('panel.look.explanation')}</p>
  <div class="designs" role="radiogroup" aria-labelledby="design">
    {#each DESIGNS as design (design)}
      <label>
        <DesignPreview {design} />
        <span>
          <input
            type="radio"
            name="design"
            value={design}
            checked={look.design === design}
            onchange={() => look.choose({ design })}
          />{NAMES[design]}
        </span>
        <small>{t(`panel.look.${design}`)}</small>
      </label>
    {/each}
  </div>
</section>

<section class="group">
  <LookFields />
</section>

<style>
  .designs {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(170px, 1fr));
    gap: 14px;
  }
  label {
    display: grid;
    align-content: start;
    gap: 8px;
    padding: 10px;
    border: 1px solid var(--field);
    border-radius: var(--corner);
    cursor: pointer;
  }
  label:has(:checked) {
    outline: 3px solid var(--link);
    outline-offset: 1px;
  }
  label:has(:focus-visible) {
    outline-style: dashed;
  }
  span {
    display: flex;
    align-items: center;
    gap: 8px;
    font-weight: var(--medium);
  }
  input {
    accent-color: var(--link);
  }
  small {
    color: var(--dim);
  }
</style>
