## Parent

`docs/prd-workbench-usability-slice.md`

## What to build

Polish batch selection and lifecycle actions for the Skill Operations Workbench. When users select multiple packages, the UI should make the selected count and available actions obvious, then refresh and clear selection after completion.

Use existing publish and mark-draft behavior. Do not add new package lifecycle states or selected-row sync/adopt semantics.

## Acceptance criteria

- [ ] Selecting one or more rows shows a visible selected count.
- [ ] Publish Selected is available from the top workflow area or immediately adjacent to the table.
- [ ] Mark Draft Selected remains available for reversible lifecycle management.
- [ ] Batch publish refreshes package statuses after completion.
- [ ] Batch mark-draft refreshes package statuses after completion.
- [ ] Successful batch operations clear the selection.
- [ ] Partial failures show which package ids failed without hiding successful changes.
- [ ] `npm run build` passes.

## Blocked by

- `docs/issues/0001-workbench-action-bar.md`
- `docs/issues/0002-skill-table-view.md`
