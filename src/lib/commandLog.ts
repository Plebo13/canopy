/** Pure helpers for the command log. */

/** Characters that never need quotes in a POSIX shell or fish. */
const SAFE_ARG = /^[A-Za-z0-9_@%+=:,./-]+$/

/** Quotes one argument so it can be pasted into a POSIX shell or fish. */
export function quoteArg(arg: string): string {
  if (SAFE_ARG.test(arg)) return arg
  return `'${arg.replaceAll("'", `'\\''`)}'`
}

/**
 * The command as a line the user can copy, for example `git commit -m 'a b'`.
 * `program` is set for programs that are not Git ("Open in").
 */
export function commandLine(args: string[], program?: string): string {
  return [program === undefined ? 'git' : quoteArg(program), ...args.map(quoteArg)].join(' ')
}

/** Adds `item` at the start and keeps at most `max` items. Returns a new array. */
export function prependCapped<T>(list: readonly T[], item: T, max: number): T[] {
  return [item, ...list.slice(0, max - 1)]
}

/** The last folder name of a path, on any platform. */
export function folderName(path: string): string {
  const parts = path.split(/[\\/]+/).filter(Boolean)
  return parts.at(-1) ?? path
}

/** Local time of day, for example `14:03:07`. */
export function timeOfDay(ms: number): string {
  const d = new Date(ms)
  return [d.getHours(), d.getMinutes(), d.getSeconds()]
    .map((n) => String(n).padStart(2, '0'))
    .join(':')
}
