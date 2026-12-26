<script lang="ts">
  interface Props {
    label: string;
    isOn: boolean;
    /** For rows of a table. */
    isSmall?: boolean;
    disabled?: boolean;
    onchange: (isOn: boolean) => void;
  }
  const { label, isOn, isSmall = false, disabled = false, onchange }: Props = $props();
</script>

<button
  type="button"
  role="switch"
  class:small={isSmall}
  aria-checked={isOn}
  aria-label={label}
  {disabled}
  onclick={() => onchange(!isOn)}
></button>

<style>
  button {
    display: flex;
    flex: none;
    width: 52px;
    height: 32px;
    padding: 4px;
    border: 0;
    border-radius: 99px;
    background: var(--switch-off, var(--field));
  }
  button::after {
    content: '';
    width: 24px;
    height: 24px;
    border-radius: 50%;
    background: #fff;
    transition: transform 0.16s;
  }
  button[aria-checked='true'] {
    background: var(--link);
  }
  button[aria-checked='true']::after {
    transform: translateX(20px);
    background: var(--switch-knob, #fff);
  }
  .small {
    width: 40px;
    height: 24px;
    padding: 3px;
  }
  .small::after {
    width: 18px;
    height: 18px;
  }
  button.small[aria-checked='true']::after {
    transform: translateX(16px);
  }
  :global([data-theme='dark']) button[aria-checked='true']::after {
    background: var(--switch-knob, var(--bg));
  }
  @media (forced-colors: active) {
    button {
      border: 1px solid;
    }
    button::after {
      background: ButtonText;
    }
  }
</style>
