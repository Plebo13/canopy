<script lang="ts">
  import { untrack } from 'svelte'
  import { clampSize, loadSize, saveSize, sizeForDrag, sizeForKey } from '../layout'

  let {
    size = $bindable(),
    min,
    max,
    storageKey,
    label,
    orientation = 'vertical',
    edge = 'end',
  }: {
    /** The size in pixels of the pane that this splitter resizes. Bind it to the pane. */
    size: number
    min: number
    max: number
    /** Saves the size in local storage under this key. Use one key per pane. */
    storageKey: string
    /** Accessible name, for example "Resize the sidebar". */
    label: string
    /** `vertical` is a bar between a left and a right pane. `horizontal` is between top and bottom. */
    orientation?: 'vertical' | 'horizontal'
    /** The side of the pane that has the splitter: `end` if the pane is left of or above it. */
    edge?: 'start' | 'end'
  } = $props()

  const defaultSize = untrack(() => size)
  let dragging = $state(false)
  let dragStart = { pointer: 0, size: 0 }

  // Read the saved size once, when the splitter appears.
  size = untrack(() => loadSize(storageKey, { min, max }, defaultSize))

  // The limits can change (for example with the window size): keep the size inside.
  $effect(() => {
    const limited = clampSize(size, { min, max })
    if (limited !== size) size = limited
  })

  const pointerPos = (event: PointerEvent) =>
    orientation === 'vertical' ? event.clientX : event.clientY

  function onpointerdown(event: PointerEvent) {
    if (event.button !== 0) return
    event.preventDefault()
    ;(event.currentTarget as HTMLElement).setPointerCapture(event.pointerId)
    dragStart = { pointer: pointerPos(event), size }
    dragging = true
  }

  function onpointermove(event: PointerEvent) {
    if (!dragging) return
    size = sizeForDrag(dragStart.size, pointerPos(event) - dragStart.pointer, { min, max }, edge)
  }

  function endDrag() {
    if (!dragging) return
    dragging = false
    saveSize(storageKey, size)
  }

  function onkeydown(event: KeyboardEvent) {
    if (event.altKey || event.ctrlKey || event.metaKey) return
    const next = sizeForKey(
      event.key,
      size,
      { min, max },
      { orientation, edge, large: event.shiftKey },
    )
    if (next === null) return
    event.preventDefault()
    size = next
    saveSize(storageKey, size)
  }

  /** Double click resets the pane to its first size. */
  function ondblclick() {
    size = clampSize(defaultSize, { min, max })
    saveSize(storageKey, size)
  }
</script>

<!-- A separator that can be focused is an interactive widget (WAI-ARIA window splitter). -->
<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
<div
  class="splitter {orientation}"
  class:dragging
  role="separator"
  tabindex="0"
  aria-label={label}
  aria-orientation={orientation}
  aria-valuenow={size}
  aria-valuemin={min}
  aria-valuemax={max}
  {onpointerdown}
  {onpointermove}
  onpointerup={endDrag}
  onpointercancel={endDrag}
  {onkeydown}
  {ondblclick}
></div>

<style>
  .splitter {
    position: relative;
    flex: none;
    background: var(--color-border);
    touch-action: none;
  }

  .vertical {
    width: 1px;
    cursor: col-resize;
  }

  .horizontal {
    height: 1px;
    cursor: row-resize;
  }

  /* A wider hit area than the visible line. */
  .splitter::before {
    content: '';
    position: absolute;
  }

  .vertical::before {
    inset: 0 -3px;
  }

  .horizontal::before {
    inset: -3px 0;
  }

  .splitter:hover,
  .splitter.dragging {
    background: var(--color-focus);
  }

  .splitter:focus-visible {
    outline: 2px solid var(--color-focus);
    outline-offset: 0;
    background: var(--color-focus);
  }
</style>
