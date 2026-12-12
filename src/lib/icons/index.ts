/** The icon set. The SVG files are from Lucide (see `README.md` and `LICENSE` in this folder). */

/** Every icon name. Add a name here when you add a file. */
export const ICON_NAMES = [
  'archive',
  'arrow-down',
  'arrow-down-to-line',
  'arrow-left',
  'arrow-right',
  'arrow-up',
  'arrow-up-from-line',
  'check',
  'chevron-down',
  'chevron-left',
  'chevron-right',
  'chevron-up',
  'circle-alert',
  'cloud',
  'columns-2',
  'copy',
  'ellipsis',
  'external-link',
  'file',
  'file-minus',
  'file-pen',
  'file-plus',
  'file-question',
  'folder',
  'folder-open',
  'folder-tree',
  'git-branch',
  'git-commit-horizontal',
  'git-merge',
  'history',
  'list',
  'package',
  'panel-left',
  'panel-right',
  'rectangle-vertical',
  'refresh-cw',
  'rows-2',
  'search',
  'tag',
  'terminal',
  'triangle-alert',
  'user-search',
  'x',
] as const

export type IconName = (typeof ICON_NAMES)[number]

const files = import.meta.glob<string>('./*.svg', {
  query: '?raw',
  import: 'default',
  eager: true,
})

/** The text between `<svg ...>` and `</svg>`. The files are our own, so it is safe to render. */
export function svgInner(svg: string): string {
  const start = svg.indexOf('>', svg.indexOf('<svg'))
  const end = svg.lastIndexOf('</svg>')
  return start === -1 || end === -1 ? '' : svg.slice(start + 1, end).trim()
}

/** The file names in this folder (without `.svg`). For tests. */
export const iconFiles: readonly string[] = Object.keys(files).map((path) =>
  path.replace(/^\.\//, '').replace(/\.svg$/, ''),
)

/** The drawing (SVG child elements) of each icon, on a 24 × 24 grid. */
export const ICONS: Readonly<Record<IconName, string>> = Object.fromEntries(
  ICON_NAMES.map((name) => [name, svgInner(files[`./${name}.svg`] ?? '')]),
) as Record<IconName, string>
