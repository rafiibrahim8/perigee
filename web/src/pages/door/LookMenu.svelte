<script lang="ts">
  import { t } from '../../lib/texts.svelte.ts';
  import LookFields from '../../parts/LookFields.svelte';

  /** Language and theme for people who are not signed in. */
  const id = $props.id();
</script>

<button
  type="button"
  popovertarget={id}
  aria-label={t('panel.account.appearance')}
  title={t('panel.account.appearance')}
>
  <svg viewBox="0 0 24 24" aria-hidden="true">
    <circle class="teeth" cx="12" cy="12" r="8.5" />
    <circle class="wheel" cx="12" cy="12" r="5.6" />
  </svg>
</button>
<div popover {id} role="group" aria-label={t('panel.account.appearance')}>
  <LookFields />
</div>

<style>
  button {
    position: absolute;
    top: 16px;
    right: 16px;
    display: grid;
    place-items: center;
    width: 44px;
    height: 44px;
    padding: 0;
    border: 0;
    border-radius: var(--button-corner);
    background: none;
    color: var(--dim);
  }
  button:is(:hover, :has(+ :popover-open)) {
    background: var(--soft);
    color: var(--text);
  }
  svg {
    width: 24px;
    height: 24px;
    fill: none;
    stroke: currentColor;
  }
  /* Eight teeth, and gaps of the same length. */
  .teeth {
    stroke-width: 3;
    stroke-dasharray: 3.338;
  }
  .wheel {
    stroke-width: 3.2;
  }
  div {
    position: fixed;
    inset: 68px 16px auto auto;
    width: min(300px, calc(100vw - 32px));
    margin: 0;
    padding: 20px;
    border: 1px solid var(--line);
    border-radius: var(--panel-corner);
    background: var(--panel);
    color: var(--text);
    box-shadow: 0 10px 30px #0005;
  }
</style>
