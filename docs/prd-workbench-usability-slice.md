## Problem Statement

The Local Web UI currently behaves like a stacked set of forms and a one-package-at-a-time viewer. For Batch Skill Management, this is frustrating: high-frequency actions sit below the main package list, long skill content creates page-level scrolling, selecting a package near the bottom can leave the detail area out of view, and the package list is too tall to scan comfortably once the registry contains dozens of skills.

The user needs the Web UI to behave as a Skill Operations Workbench: a task-focused workspace for importing, understanding, publishing, syncing, and checking skills in batches.

## Solution

Rework the Local Web UI into a Workbench Usability Slice without changing backend semantics. The first slice should make the main workflow visible and efficient:

- Put high-frequency actions in a pinned or top-level Workbench Action Bar.
- Replace the tall package card list with a denser Skill Table View.
- Show a short Chinese Plain-Language Skill Summary for each selected skill and in the scanning surface.
- Keep the selected skill's summary, metadata, and actions visible in a Sticky Skill Detail Pane.
- Make raw `SKILL.md` content scroll inside the detail pane instead of stretching the whole page.
- Keep Export Targets available from a top entry point without letting settings dominate the main workflow.

## User Stories

1. As a registry operator, I want install, search, publish, sync, adopt, and export target access visible near the top, so that I do not scroll to find common actions.
2. As a registry operator, I want to scan many skills in a dense table, so that 50 or more skills do not feel like an endless card list.
3. As a registry operator, I want each row to show a short Chinese plain-language summary, so that I can understand a skill before opening raw content.
4. As a registry operator, I want status visible beside each skill, so that I can distinguish draft and published packages while scanning.
5. As a registry operator, I want source or category visible in the list, so that imported and adopted skills are easier to distinguish.
6. As a registry operator, I want version visible in the list, so that I can compare package state without opening details.
7. As a registry operator, I want to select multiple draft skills, so that I can publish them together.
8. As a registry operator, I want the selected count visible when I select rows, so that batch actions feel controlled.
9. As a registry operator, I want Publish Selected to refresh package statuses and clear selection, so that the result is obvious.
10. As a registry operator, I want Mark Draft Selected to remain available for reversible lifecycle management, so that published skills can be moved back to draft when appropriate.
11. As a registry operator, I want selecting a skill near the bottom of the list to immediately show details beside it, so that I do not have to scroll back to the top.
12. As a registry operator, I want the detail pane header to stay visible, so that the selected skill's summary and actions remain in context.
13. As a registry operator, I want raw `SKILL.md` content to scroll independently, so that long content does not break the page layout.
14. As a registry operator, I want Export Targets accessible from the top, so that target configuration is available without taking over the first viewport.
15. As a registry operator, I want Sync and Adopt to remain global actions, so that their behavior matches the current registry model.
16. As a registry operator, I want filters to remain client-side for this slice, so that the UI stays fast without adding backend pagination.
17. As a mobile or narrow-screen user, I want the layout to degrade into a readable single-column flow, so that controls and detail content do not overlap.

## Implementation Decisions

- The first implementation is a Workbench Usability Slice, not a full product redesign.
- The Rust Core, Local API, and persistence model remain unchanged.
- The Web Frontend owns the first slice: layout, client-side filtering, table presentation, detail presentation, and batch action presentation.
- The Workbench Action Bar should be the default top-level entry point for high-frequency operations.
- Export Targets should move out of a large always-visible card and into a top-level settings entry such as a compact panel, drawer, or modal-like section.
- The package browsing surface should default to a Skill Table View instead of a tall card list.
- The table should prioritize scanning: selection, skill name/id, Plain-Language Skill Summary, status, category/source, and version.
- Plain-Language Skill Summary is generated for display only in this slice. It should not require a database field, migration, or API change.
- The Sticky Skill Detail Pane should show summary, metadata, and actions above raw content.
- Raw `SKILL.md` content should have its own scroll area.
- Batch operations should use the existing publish and mark-draft API behavior.
- Sync and Adopt remain global actions, not selected-row actions.
- No skill content editing is included in this slice.
- No server-side pagination is included in this slice.

## Testing Decisions

- Test the feature at the Web Frontend seam because this PRD changes interaction layout, not registry behavior.
- `npm run build` must pass after frontend changes.
- Use browser or Playwright verification for layout behavior rather than unit tests that lock implementation details.
- Screenshot checks should cover:
  - First viewport shows high-frequency Workbench actions.
  - A registry with 50 packages shows a dense package surface.
  - Selecting a package near the bottom keeps details visible without page-level scroll gymnastics.
  - Raw skill content scrolls inside the detail pane.
  - Narrow viewport does not overlap controls or truncate button text.
- Existing Rust tests are not the primary gate because no Rust behavior should change.

## Out of Scope

- Editing `SKILL.md` content in the Web UI.
- Persisting Chinese summaries in SQLite.
- Adding a summary generation backend or LLM integration.
- Server-side pagination or backend filtering.
- Changing sync semantics.
- Per-selection sync/adopt.
- Adding new package lifecycle states.
- Reworking the canonical package model.

## Further Notes

The user accepted the recommended posture that the Local Web UI should be a Skill Operations Workbench optimized for Batch Skill Management. The accepted acceptance criteria are:

- Opening the page shows Install, Search/Filter, Publish Selected, Sync, Adopt, and Export Targets access in the first viewport.
- The default package surface shows at least 15 skills in one desktop viewport.
- Each row shows name, Chinese plain-language summary, status, category/source, and version.
- Selecting any skill shows summary, metadata, and Publish action without requiring the user to scroll the page back to the top.
- Raw `SKILL.md` content scrolls independently inside the detail area.
- Export Targets no longer occupy a large permanent first-viewport card.
- Narrow screens remain readable and non-overlapping.
