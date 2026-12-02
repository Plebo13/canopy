<script lang="ts">
  import { ICONS, type IconName } from '../icons'

  let {
    name,
    size = 16,
    label,
  }: {
    name: IconName
    /** Width and height in pixels. */
    size?: number
    /** Accessible name. Without it, the icon is decorative and hidden from screen readers. */
    label?: string
  } = $props()
</script>

<svg
  class="icon"
  xmlns="http://www.w3.org/2000/svg"
  width={size}
  height={size}
  viewBox="0 0 24 24"
  fill="none"
  stroke="currentColor"
  stroke-width="2"
  stroke-linecap="round"
  stroke-linejoin="round"
  role={label ? 'img' : undefined}
  aria-label={label}
  aria-hidden={label ? undefined : 'true'}
  focusable="false"
>
  <!-- Our own SVG files (see src/lib/icons), never user input. -->
  <!-- eslint-disable-next-line svelte/no-at-html-tags -->
  {@html ICONS[name]}
</svg>

<style>
  .icon {
    flex: none;
    vertical-align: middle;
  }
</style>
