<script lang="ts">
  import type { Token } from '../highlight'

  /**
   * One line of code. With tokens, each one is a text span with a class that
   * the stylesheet colours. Without them, the plain text. The text is never
   * parsed as HTML.
   */
  let { text, tokens }: { text: string; tokens?: Token[] | null } = $props()
</script>

{#if tokens}{#each tokens as token, i (i)}{#if token.classes}<span class={token.classes}>
        {token.text}
      </span>{:else}{token.text}{/if}{/each}{:else}{text}{/if}
