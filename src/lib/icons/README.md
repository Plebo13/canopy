# Icons

The SVG files in this folder come from [Lucide](https://lucide.dev), version 1.85.0
(`lucide-static`). Lucide is under the ISC license. Some icons are derived from
Feather (MIT). The notice for both is in `LICENSE`. Keep it when you add icons.

Rules:

- Copy the file without a change. The file name is the icon name.
- Add the name to `ICON_NAMES` in `index.ts`. A test checks that the list and the folder match.
- Draw icons with `Icon.svelte`. The icons use `currentColor`, so CSS colours them.

| Use                | Icons                                                                                                                              |
| ------------------ | ---------------------------------------------------------------------------------------------------------------------------------- |
| Toolbar            | `refresh-cw` (fetch), `arrow-down-to-line` (pull), `arrow-up-from-line` (push), `archive` (stash), `git-branch`, `ellipsis` (more) |
| Sidebar rows       | `git-branch`, `cloud` (remote), `tag`, `package` (stash entry), `folder`, `folder-open`                                            |
| Ahead and behind   | `arrow-down`, `arrow-up`                                                                                                           |
| Tree and list      | `chevron-right`, `chevron-down`, `chevron-left`, `chevron-up`, `file`, `folder-tree`, `list`                                       |
| Status: added      | `file-plus`                                                                                                                        |
| Status: modified   | `file-pen`                                                                                                                         |
| Status: deleted    | `file-minus`                                                                                                                       |
| Status: renamed    | `arrow-right`                                                                                                                      |
| Status: conflicted | `triangle-alert`                                                                                                                   |
| Status: untracked  | `file-question`                                                                                                                    |
| Commit and merge   | `git-commit-horizontal`, `git-merge`                                                                                               |
| Diff header        | `rows-2` (inline), `columns-2` (side by side), `history`, `user-search` (blame)                                                    |
| Merge editor       | `panel-left` (take left), `panel-right` (take right), `rectangle-vertical` (take base, the middle pane)                            |
| Other              | `terminal`, `external-link`, `arrow-left` (previous), `arrow-right` (next), `check`, `x`, `search`, `circle-alert`                 |
