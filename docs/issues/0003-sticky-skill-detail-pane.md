## Parent

`docs/prd-workbench-usability-slice.md`

## What to build

Rework the skill detail area into a Sticky Skill Detail Pane. Selecting any skill, including one near the bottom of a long package list, should keep the selected skill's plain-language summary, metadata, and primary action visible without requiring the user to scroll the whole page back to the top.

The raw `SKILL.md` content should scroll inside the detail pane so long skill content does not stretch the page or create a large blank area next to the selected package row.

## Acceptance criteria

- [ ] Selecting a package near the bottom of the list immediately shows its details in the current viewport.
- [ ] The detail pane keeps the selected skill's Chinese plain-language summary, metadata, status, and Publish action visible above raw content.
- [ ] Raw `SKILL.md` content scrolls inside the detail pane rather than forcing page-level scrolling.
- [ ] Long raw content does not create a large blank area in the main layout.
- [ ] Published Versions remain available for the selected package.
- [ ] `npm run build` passes.
- [ ] Browser verification confirms the selected bottom-row package and its detail header are visible together.

## Blocked by

- `docs/issues/0002-skill-table-view.md`
