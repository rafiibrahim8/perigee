<script lang="ts">
  /** Text that turns bold once it is chosen, without moving its neighbours. */
  interface Props {
    text: string;
  }
  const { text }: Props = $props();
</script>

<span data-text={text}>{text}</span>

<style>
  span {
    display: inline-grid;
  }
  /* Always takes the room of both, because either may be the wider one. */
  span::before,
  span::after {
    order: 1;
    height: 0;
    overflow: hidden;
    font-weight: var(--regular);
    visibility: hidden;
    content: attr(data-text) / '';
  }
  span::after {
    font-weight: var(--medium);
  }
</style>
