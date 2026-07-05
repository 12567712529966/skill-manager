## Parent

`docs/prd-workbench-usability-slice.md`

## What to build

Create a top-level Workbench Action Bar for the Local Web UI so high-frequency Batch Skill Management operations are visible in the first viewport. The user should be able to reach install, search/filter, publish selected, sync, adopt, and export target configuration without scrolling to the bottom of the page.

Export Targets should remain available from this top area, but should not occupy a large permanent card in the main workflow. A compact expandable panel, drawer-like section, or similarly lightweight interaction is acceptable.

Do not change Rust Core, Local API, sync semantics, or persistence behavior.

## Acceptance criteria

- [ ] Opening the Web UI on a desktop viewport shows Install, Search/Filter, Publish Selected, Sync, Adopt, and Export Targets access in the first viewport.
- [ ] Export Targets no longer occupy a large always-visible card below the package list.
- [ ] Sync and Adopt remain global operations and do not depend on selected rows.
- [ ] Install still accepts a local path or Git/GitHub source and imports draft packages through the existing behavior.
- [ ] Search/filter remains available from the top workflow area.
- [ ] `npm run build` passes.
- [ ] Narrow viewport layout remains readable and button text does not overlap or overflow.

## Blocked by

None - can start immediately.
