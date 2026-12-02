import { describe, expect, it } from 'vitest'
import {
  bindingText,
  formatBinding,
  isTextEntry,
  matchesBinding,
  scopedShortcutFor,
  shortcutFor,
  SHORTCUTS,
  GROUPS,
  type Binding,
  type KeyInput,
} from './shortcuts'

const key = (k: string, mods: Partial<KeyInput> = {}): KeyInput => ({
  key: k,
  metaKey: false,
  ctrlKey: false,
  shiftKey: false,
  altKey: false,
  ...mods,
})

/** The key event that a user makes when they press `binding`. */
function press(binding: Binding, isMac: boolean): KeyInput {
  const letter = binding.key.length === 1 && /[a-z]/i.test(binding.key)
  return key(binding.shift && letter ? binding.key.toUpperCase() : binding.key, {
    metaKey: binding.mod === true && isMac,
    ctrlKey: binding.ctrl === true || (binding.mod === true && !isMac),
    shiftKey: binding.shift === true,
    altKey: binding.alt === true,
  })
}

const page = { isMac: false, textField: false, modal: false }

/** A string that is the same for two bindings that one key press can both match. */
function signature(binding: Binding, isMac: boolean): string {
  const ctrl = binding.ctrl === true || (binding.mod === true && !isMac)
  const meta = binding.mod === true && isMac
  const shift = binding.key.length > 1 || /[a-z0-9]/i.test(binding.key) ? !!binding.shift : '*'
  return [ctrl, meta, !!binding.alt, shift, binding.key.toLowerCase()].join('|')
}

describe('the registry', () => {
  it('has unique IDs and labels, and every shortcut has a key', () => {
    expect(new Set(SHORTCUTS.map((s) => s.id)).size).toBe(SHORTCUTS.length)
    expect(new Set(SHORTCUTS.map((s) => s.label)).size).toBe(SHORTCUTS.length)
    for (const s of SHORTCUTS) {
      expect(s.keys.length, s.id).toBeGreaterThan(0)
      expect(GROUPS, s.id).toContain(s.group)
    }
  })

  it.each([true, false])('has no key combination twice (macOS: %s)', (isMac) => {
    // A shortcut of a dialog may share a key with the app, but not with its own dialog.
    const seen = new Map<string, string>()
    for (const s of SHORTCUTS) {
      for (const binding of s.keys) {
        const sig = `${s.scope ?? 'app'}|${signature(binding, isMac)}`
        expect(seen.get(sig), `${s.id} uses ${bindingText(binding, isMac)} twice`).toBeUndefined()
        seen.set(sig, s.id)
      }
    }
  })

  it.each([true, false])('runs the right shortcut for each of its keys (macOS: %s)', (isMac) => {
    for (const s of SHORTCUTS) {
      for (const binding of s.keys) {
        const event = press(binding, isMac)
        if (s.scope) {
          // The app does not run it; its dialog does.
          expect(scopedShortcutFor(event, s.scope, isMac)?.id, s.id).toBe(s.id)
          expect(shortcutFor(event, { ...page, isMac })?.id ?? null, s.id).not.toBe(s.id)
          continue
        }
        const found = shortcutFor(event, { ...page, isMac })
        // The macOS app menu owns Cmd+W; the page never sees it.
        expect(found?.id ?? null, s.id).toBe(s.menuOnMac && isMac ? null : s.id)
      }
    }
  })
})

describe('matchesBinding', () => {
  const open: Binding = { key: 'o', mod: true }

  it('uses Cmd on macOS and Ctrl elsewhere', () => {
    expect(matchesBinding(key('o', { metaKey: true }), open, true)).toBe(true)
    expect(matchesBinding(key('o', { ctrlKey: true }), open, true)).toBe(false)
    expect(matchesBinding(key('o', { ctrlKey: true }), open, false)).toBe(true)
    expect(matchesBinding(key('o', { metaKey: true }), open, false)).toBe(false)
  })

  it('does not match with extra modifiers or without the modifier', () => {
    expect(matchesBinding(key('o', { ctrlKey: true, shiftKey: true }), open, false)).toBe(false)
    expect(matchesBinding(key('o', { ctrlKey: true, altKey: true }), open, false)).toBe(false)
    expect(matchesBinding(key('o'), open, false)).toBe(false)
  })

  it('ignores the case of letters, which Shift and Caps Lock change', () => {
    const log: Binding = { key: 'l', mod: true, shift: true }
    expect(matchesBinding(key('L', { metaKey: true, shiftKey: true }), log, true)).toBe(true)
    expect(matchesBinding(key('l', { metaKey: true }), log, true)).toBe(false)
  })

  it('matches a symbol with any Shift state, because layouts differ', () => {
    const slash: Binding = { key: '/', mod: true }
    expect(matchesBinding(key('/', { ctrlKey: true }), slash, false)).toBe(true)
    expect(matchesBinding(key('/', { ctrlKey: true, shiftKey: true }), slash, false)).toBe(true)
    const question: Binding = { key: '?' }
    expect(matchesBinding(key('?', { shiftKey: true }), question, false)).toBe(true)
    expect(matchesBinding(key('?'), question, false)).toBe(true)
    expect(matchesBinding(key('?', { ctrlKey: true }), question, false)).toBe(false)
  })

  it('tells Ctrl+Tab and Ctrl+Shift+Tab apart, also on macOS', () => {
    const next: Binding = { key: 'Tab', ctrl: true }
    const previous: Binding = { key: 'Tab', ctrl: true, shift: true }
    const tab = key('Tab', { ctrlKey: true })
    const shiftTab = key('Tab', { ctrlKey: true, shiftKey: true })
    expect(matchesBinding(tab, next, true)).toBe(true)
    expect(matchesBinding(tab, previous, true)).toBe(false)
    expect(matchesBinding(shiftTab, previous, true)).toBe(true)
    expect(matchesBinding(shiftTab, next, true)).toBe(false)
  })
})

describe('shortcutFor', () => {
  const ctrl = (k: string, mods: Partial<KeyInput> = {}) => key(k, { ctrlKey: true, ...mods })

  it('does not run fetch, push or stage in a text field', () => {
    const typing = { ...page, textField: true }
    expect(shortcutFor(ctrl('F', { shiftKey: true }), typing)).toBeNull()
    expect(shortcutFor(ctrl('P', { shiftKey: true }), typing)).toBeNull()
    expect(shortcutFor(ctrl('S', { shiftKey: true }), typing)).toBeNull()
    expect(shortcutFor(ctrl('F', { shiftKey: true }), page)?.id).toBe('fetch')
  })

  it('runs commit from a text field', () => {
    expect(shortcutFor(ctrl('Enter'), { ...page, textField: true })?.id).toBe('commit')
  })

  it('does not open the help with ? while typing, but with Ctrl+/', () => {
    const typing = { ...page, textField: true }
    expect(shortcutFor(key('?', { shiftKey: true }), typing)).toBeNull()
    expect(shortcutFor(key('?', { shiftKey: true }), page)?.id).toBe('help')
    expect(shortcutFor(ctrl('/'), typing)?.id).toBe('help')
  })

  it('runs nothing while a dialog or menu is open, not even the help', () => {
    const dialog = { ...page, modal: true }
    expect(shortcutFor(ctrl('o'), dialog)).toBeNull()
    expect(shortcutFor(ctrl('Enter'), dialog)).toBeNull()
    expect(shortcutFor(ctrl('/'), dialog)).toBeNull()
    expect(shortcutFor(key('?', { shiftKey: true }), dialog)).toBeNull()
  })

  it('runs only the help keys while the help is the only thing open', () => {
    const help = { ...page, modal: true, helpOnly: true }
    expect(shortcutFor(ctrl('o'), help)).toBeNull()
    expect(shortcutFor(ctrl('Enter'), help)).toBeNull()
    expect(shortcutFor(ctrl('/'), help)?.id).toBe('help')
    expect(shortcutFor(key('?', { shiftKey: true }), help)?.id).toBe('help')
  })

  it('ignores key repeat and text composition', () => {
    expect(shortcutFor(ctrl('o', { repeat: true }), page)).toBeNull()
    expect(shortcutFor(ctrl('o', { isComposing: true }), page)).toBeNull()
  })

  it('leaves the keys of the app menu to the menu on macOS only', () => {
    expect(shortcutFor(key('w', { metaKey: true }), { ...page, isMac: true })).toBeNull()
    expect(shortcutFor(ctrl('w'), page)?.id).toBe('close-tab')
  })

  it('ignores keys that are not shortcuts', () => {
    expect(shortcutFor(key('a'), page)).toBeNull()
    expect(shortcutFor(ctrl('c'), page)).toBeNull()
  })
})

describe('isTextEntry', () => {
  const make = (html: string) => {
    document.body.innerHTML = html
    return document.body.firstElementChild
  }

  it('is true for text fields', () => {
    expect(isTextEntry(make('<input />'))).toBe(true)
    expect(isTextEntry(make('<input type="password" />'))).toBe(true)
    expect(isTextEntry(make('<textarea></textarea>'))).toBe(true)
    const editable = make('<div contenteditable="true"><b>x</b></div>')
    expect(isTextEntry(editable)).toBe(true)
    expect(isTextEntry(editable?.firstElementChild ?? null)).toBe(true)
  })

  it('is false for buttons, check boxes and other elements', () => {
    expect(isTextEntry(make('<input type="checkbox" />'))).toBe(false)
    expect(isTextEntry(make('<button>x</button>'))).toBe(false)
    expect(isTextEntry(make('<ul tabindex="0"></ul>'))).toBe(false)
    expect(isTextEntry(null)).toBe(false)
  })
})

describe('key names', () => {
  it('uses symbols on macOS and words elsewhere', () => {
    const commit = SHORTCUTS.find((s) => s.id === 'commit')!.keys[0]
    expect(formatBinding(commit, true)).toEqual(['⌘', '↩'])
    expect(formatBinding(commit, false)).toEqual(['Ctrl', 'Enter'])
    const log = { key: 'l', mod: true, shift: true }
    expect(bindingText(log, true)).toBe('⇧⌘L')
    expect(bindingText(log, false)).toBe('Ctrl+Shift+L')
  })

  it('shows Ctrl on macOS for a binding that needs the Ctrl key', () => {
    expect(bindingText({ key: 'Tab', ctrl: true }, true)).toBe('⌃⇥')
    expect(bindingText({ key: 'Tab', ctrl: true }, false)).toBe('Ctrl+Tab')
    expect(bindingText({ key: 'ArrowRight', mod: true, alt: true }, true)).toBe('⌥⌘→')
    expect(bindingText({ key: '?' }, false)).toBe('?')
  })
})
