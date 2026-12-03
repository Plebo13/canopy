<script lang="ts">
  import { avatarColor, avatarHue, initials } from '../avatar'

  let {
    name,
    email = '',
    size = 32,
  }: {
    name: string
    /** The colour comes from the email, so one person keeps one colour. */
    email?: string
    /** Width and height in pixels. */
    size?: number
  } = $props()
</script>

<!-- Decorative: the name is always next to the avatar. -->
<span
  class="avatar"
  aria-hidden="true"
  style:width="{size}px"
  style:height="{size}px"
  style:font-size="{Math.round(size * 0.4)}px"
  style:background={avatarColor(avatarHue(email || name))}
>
  {initials(name)}
</span>

<style>
  .avatar {
    flex: none;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    border-radius: 50%;
    color: #fff;
    font-weight: 600;
    line-height: 1;
    user-select: none;
  }
</style>
