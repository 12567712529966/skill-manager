## Parent

`docs/prd-workbench-usability-slice.md`

## What to build

Replace the tall package card list with a dense Skill Table View optimized for Batch Skill Management. The browsing surface should make many skills scannable at once and show the information needed for quick triage: selection, package name/id, Chinese plain-language summary, lifecycle status, category/source, and version.

Plain-language summaries are display-only in this slice. They should be generated in the Web Frontend from existing package fields and should not require database migrations, new API fields, or persisted edits.

## Acceptance criteria

- [ ] The default package browsing surface is a dense table or table-like list rather than tall cards.
- [ ] A desktop viewport can show at least 15 package rows without page-level scrolling through oversized cards.
- [ ] Each row shows package name/id, a Chinese plain-language summary, status, category or source, and version.
- [ ] Existing client-side filters still work with the new table view.
- [ ] Row selection still supports batch actions.
- [ ] Selecting a row still updates the active package.
- [ ] `npm run build` passes.
- [ ] Narrow viewport layout remains readable without text overlap.

## Blocked by

None - can start immediately.
