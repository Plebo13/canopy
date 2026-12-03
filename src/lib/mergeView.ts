/**
 * The CodeMirror 6 views of the merge editor. The model in `mergeEditor.ts`
 * decides what is in the panes. This file only shows it.
 *
 * - A side pane (left, right, base) is read-only. It marks the lines of each
 *   conflict.
 * - The result pane can be edited. Open conflicts in it cannot.
 */
import { historyKeymap, history, standardKeymap } from '@codemirror/commands'
import {
  Annotation,
  Compartment,
  EditorState,
  StateEffect,
  StateField,
  Transaction,
  type Extension,
  type Range,
} from '@codemirror/state'
import {
  Decoration,
  EditorView,
  WidgetType,
  keymap,
  lineNumbers,
  type DecorationSet,
} from '@codemirror/view'
import {
  conflictAtLine,
  isEditAllowed,
  isOpen,
  mapBlocks,
  type Block,
  type Change,
  type LineRange,
  type Pane,
} from './mergeEditor'

export type SideKind = 'left' | 'base' | 'right'

/** Marks a transaction that the model made, as opposed to one from the user. */
const fromModel = Annotation.define<boolean>()

const mergeTheme = EditorView.theme({
  '&': {
    height: '100%',
    fontSize: 'var(--font-size-sm)',
    color: 'var(--color-text)',
    backgroundColor: 'var(--color-bg)',
  },
  '&.cm-focused': { outline: '2px solid var(--color-focus)', outlineOffset: '-2px' },
  '.cm-scroller': { fontFamily: 'var(--font-mono)', lineHeight: '1.5', overflow: 'auto' },
  '.cm-content': { padding: '0', caretColor: 'var(--color-text)' },
  '.cm-gutters': {
    color: 'var(--color-text-muted)',
    backgroundColor: 'var(--color-surface)',
    border: 'none',
    borderRight: '1px solid var(--color-border)',
  },
  '.cm-line': { padding: '0 var(--space-2)', borderLeft: '3px solid transparent' },
  '.cm-block-left': {
    backgroundColor: 'var(--color-status-added-bg)',
    borderLeftColor: 'var(--color-status-added)',
  },
  '.cm-block-right': {
    backgroundColor: 'var(--color-status-renamed-bg)',
    borderLeftColor: 'var(--color-status-renamed)',
  },
  '.cm-block-base': {
    backgroundColor: 'var(--color-status-modified-bg)',
    borderLeftColor: 'var(--color-status-modified)',
  },
  // An open conflict is red and cannot be edited. A chosen one is green.
  '.cm-block-open': {
    backgroundColor: 'var(--color-status-deleted-bg)',
    borderLeftColor: 'var(--color-danger)',
  },
  '.cm-block-chosen': {
    backgroundColor: 'var(--color-status-added-bg)',
    borderLeftColor: 'var(--color-status-added)',
  },
  // The selected conflict has a thicker bar, so it does not rely on color alone.
  '.cm-block-active': { borderLeftWidth: '8px', paddingLeft: 'calc(var(--space-2) - 5px)' },
  '.cm-block-note': {
    padding: '0 var(--space-2)',
    color: 'var(--color-text-muted)',
    fontFamily: 'var(--font-sans)',
    fontStyle: 'italic',
    borderLeft: '3px solid var(--color-border)',
  },
})

/** A line of text in a pane that has no lines for a conflict. */
class NoteWidget extends WidgetType {
  constructor(readonly text: string) {
    super()
  }

  eq(other: NoteWidget): boolean {
    return other.text === this.text
  }

  toDOM(): HTMLElement {
    const el = document.createElement('div')
    el.className = 'cm-block-note'
    el.textContent = this.text
    return el
  }
}

/** The offset of the start of line `line` (from 0). A line past the end gives the end. */
function lineStart(state: EditorState, line: number): number {
  return line < state.doc.lines ? state.doc.line(line + 1).from : state.doc.length
}

/** The number of lines of text in a pane. The empty last line after the last newline is none. */
export function lineCount(view: EditorView): number {
  return Math.max(0, view.state.doc.lines - 1)
}

function lineDecorations(
  state: EditorState,
  ranges: readonly LineRange[],
  classes: (index: number) => string,
  emptyNote: string,
): DecorationSet {
  const out: Range<Decoration>[] = []
  ranges.forEach((r, i) => {
    if (r.from === r.to) {
      const widget = Decoration.widget({ widget: new NoteWidget(emptyNote), block: true, side: -1 })
      out.push(widget.range(lineStart(state, r.from)))
      return
    }
    const line = Decoration.line({ class: classes(i) })
    for (let l = r.from; l < r.to; l++) out.push(line.range(lineStart(state, l)))
  })
  return Decoration.set(out, true)
}

const setActive = StateEffect.define<number>()

function pickLanguage(): { compartment: Compartment; set(view: EditorView, ext: Extension): void } {
  const compartment = new Compartment()
  return {
    compartment,
    set: (view, ext) => view.dispatch({ effects: compartment.reconfigure(ext) }),
  }
}

/** The common parts of all panes. */
function base(label: string, readOnly: boolean): Extension[] {
  return [
    mergeTheme,
    lineNumbers(),
    EditorView.contentAttributes.of({
      'aria-label': label,
      ...(readOnly ? { 'aria-readonly': 'true' } : {}),
    }),
  ]
}

/** What the views need to know about each other. */
export interface PaneView {
  view: EditorView
  /** Marks conflict `index` as the selected one. */
  setActive(index: number): void
  /** Shows the conflicts in the language of the file. The default is plain text. */
  setLanguage(extension: Extension): void
  /** The lines where the panes line up (see `anchors` in `mergeEditor.ts`). */
  ranges(): LineRange[]
  destroy(): void
}

export interface SidePaneOptions {
  pane: Pane
  kind: SideKind
  label: string
  /** The caret moved into conflict `index`. */
  onSelect(index: number): void
  /** The user pressed Enter in conflict `index`. */
  onEnter(index: number): void
}

export function createSidePane(parent: HTMLElement, options: SidePaneOptions): PaneView {
  const { pane, kind, label } = options
  const language = pickLanguage()

  const field = StateField.define<{ active: number; decorations: DecorationSet }>({
    create: (state) => ({
      active: -1,
      decorations: sideDecorations(state, -1),
    }),
    update(value, tr) {
      for (const effect of tr.effects) {
        if (effect.is(setActive)) {
          return { active: effect.value, decorations: sideDecorations(tr.state, effect.value) }
        }
      }
      return value
    },
    provide: (f) => EditorView.decorations.from(f, (v) => v.decorations),
  })

  function sideDecorations(state: EditorState, active: number): DecorationSet {
    return lineDecorations(
      state,
      pane.ranges,
      (i) => `cm-block-${kind}${i === active ? ' cm-block-active' : ''}`,
      'No lines on this side',
    )
  }

  const lineOfHead = (state: EditorState) => state.doc.lineAt(state.selection.main.head).number - 1

  const view = new EditorView({
    parent,
    state: EditorState.create({
      doc: pane.text,
      extensions: [
        base(label, true),
        EditorState.readOnly.of(true),
        field,
        language.compartment.of([]),
        keymap.of([
          {
            key: 'Enter',
            run: (v) => {
              const index = conflictAtLine(pane.ranges, lineOfHead(v.state))
              if (index < 0) return false
              options.onEnter(index)
              return true
            },
          },
          ...standardKeymap,
        ]),
        EditorView.updateListener.of((u) => {
          if (!u.selectionSet) return
          const index = conflictAtLine(pane.ranges, lineOfHead(u.state))
          if (index >= 0) options.onSelect(index)
        }),
      ],
    }),
  })

  return {
    view,
    setActive: (index) => view.dispatch({ effects: setActive.of(index) }),
    setLanguage: (ext) => language.set(view, ext),
    ranges: () => pane.ranges,
    destroy: () => view.destroy(),
  }
}

export interface ResultPaneOptions {
  doc: string
  blocks: Block[]
  label: string
  /** The caret moved into conflict `index`. */
  onSelect(index: number): void
  /** The user changed the text. The pane has the change already. */
  onEdit(changes: Change[]): void
}

export interface ResultPane extends PaneView {
  /** Applies a change of the model: the new blocks go with it. */
  apply(change: Change, blocks: Block[]): void
  /** The text now. */
  text(): string
}

const changesOf = (changes: Transaction['changes']): Change[] => {
  const out: Change[] = []
  changes.iterChanges((from, to, _fromB, _toB, inserted) =>
    out.push({ from, to, insert: inserted.toString() }),
  )
  return out
}

const setBlocks = StateEffect.define<Block[]>()

export function createResultPane(parent: HTMLElement, options: ResultPaneOptions): ResultPane {
  const language = pickLanguage()

  interface Value {
    blocks: Block[]
    active: number
    decorations: DecorationSet
  }

  function decorate(state: EditorState, blocks: Block[], active: number): DecorationSet {
    const ranges = blocks.map((b) => ({
      from: state.doc.lineAt(b.from).number - 1,
      to: state.doc.lineAt(b.to).number - 1,
    }))
    return lineDecorations(
      state,
      ranges,
      (i) =>
        `${isOpen(blocks[i]) ? 'cm-block-open' : 'cm-block-chosen'}${i === active ? ' cm-block-active' : ''}`,
      'The chosen side has no lines',
    )
  }

  /** The conflicts of the result. They move with the text, as in `applyChanges`. */
  const field = StateField.define<Value>({
    create: (state) => ({
      blocks: options.blocks,
      active: -1,
      decorations: decorate(state, options.blocks, -1),
    }),
    update(value, tr) {
      let { blocks, active } = value
      let changed = false
      if (tr.docChanged) {
        blocks = mapBlocks(blocks, changesOf(tr.changes))
        changed = true
      }
      for (const effect of tr.effects) {
        if (effect.is(setBlocks)) {
          blocks = effect.value
          changed = true
        } else if (effect.is(setActive)) {
          active = effect.value
          changed = true
        }
      }
      return changed ? { blocks, active, decorations: decorate(tr.state, blocks, active) } : value
    },
    provide: (f) => EditorView.decorations.from(f, (v) => v.decorations),
  })

  const view = new EditorView({
    parent,
    state: EditorState.create({
      doc: options.doc,
      extensions: [
        base(options.label, false),
        field,
        language.compartment.of([]),
        history(),
        // Open conflicts are read-only: a change from the user that touches one is dropped.
        EditorState.transactionFilter.of((tr) => {
          if (!tr.docChanged || tr.annotation(fromModel)) return tr
          const { blocks } = tr.startState.field(field)
          const doc = tr.startState.doc
          const ok = isEditAllowed(
            blocks,
            (pos) => doc.sliceString(pos, pos + 1),
            changesOf(tr.changes),
          )
          return ok ? tr : []
        }),
        // Tab moves the focus, so a keyboard user can leave the pane.
        keymap.of([...standardKeymap, ...historyKeymap]),
        EditorView.updateListener.of((u) => {
          if (u.docChanged && !u.transactions.some((t) => t.annotation(fromModel))) {
            options.onEdit(changesOf(u.changes))
          }
          if (u.selectionSet && !u.docChanged) {
            const head = u.state.selection.main.head
            const index = u.state
              .field(field)
              .blocks.findIndex((b) => head >= b.from && head < b.to)
            if (index >= 0) options.onSelect(index)
          }
        }),
      ],
    }),
  })

  return {
    view,
    setActive: (index) => view.dispatch({ effects: setActive.of(index) }),
    setLanguage: (ext) => language.set(view, ext),
    ranges: () =>
      view.state.field(field).blocks.map((b) => ({
        from: view.state.doc.lineAt(b.from).number - 1,
        to: view.state.doc.lineAt(b.to).number - 1,
      })),
    apply: (change, blocks) =>
      view.dispatch({
        changes: change,
        effects: setBlocks.of(blocks),
        annotations: [fromModel.of(true), Transaction.addToHistory.of(false)],
      }),
    text: () => view.state.doc.toString(),
    destroy: () => view.destroy(),
  }
}

/** The height in pixels of the top of line `line` (from 0, can have a fraction). */
export function lineToY(view: EditorView, line: number): number {
  const whole = Math.floor(line)
  const doc = view.state.doc
  const target = doc.line(Math.min(Math.max(whole, 0), doc.lines - 1) + 1)
  const block = view.lineBlockAt(target.from)
  return block.top + (line - whole) * block.height
}

/** The line (with a fraction) at height `y` pixels. The reverse of `lineToY`. */
export function yToLine(view: EditorView, y: number): number {
  const block = view.lineBlockAtHeight(Math.max(0, y))
  const line = view.state.doc.lineAt(block.from).number - 1
  return line + (block.height > 0 ? (y - block.top) / block.height : 0)
}
