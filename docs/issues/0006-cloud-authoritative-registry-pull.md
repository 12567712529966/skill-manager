## Labels

`ready-for-agent`

## Parent

`docs/prd-cloud-authoritative-registry-pull.md`

## What to build

Implement the first cloud deployment slice for the Agent Skill Registry: one cloud-hosted Authoritative Registry served by `skillmgr serve`, plus a client-side Cloud Pull workflow that exports Published Skill Versions into explicitly configured local Export Targets.

The server should support a cloud Registry Serving Mode with Single-Token Cloud Authentication for registry APIs. The Cloud Web UI should manage the Authoritative Registry but must not perform Machine-Local Export Operations such as Local Sync, Adoption, or Export Target editing.

The client workflow should perform a Full Published Pull from the Authoritative Registry. It should fetch canonical package data, use local Client Adapters to materialize Exported Skills, maintain a machine-local Pull Manifest, and produce a Pull Report.

## Acceptance criteria

- [ ] `skillmgr serve` supports a cloud Registry Serving Mode without introducing a separate server binary.
- [ ] In cloud Registry Serving Mode, `/api/*` requires Cloud API Authentication.
- [ ] Local Registry Serving Mode preserves the existing unauthenticated loopback-style API behavior.
- [ ] The first Cloud API Authentication implementation uses one server-configured token.
- [ ] Cloud Pull can read published canonical package data from the Authoritative Registry over HTTP.
- [ ] Cloud Pull exports Published Skill Versions only; Draft Skill Versions are not exported.
- [ ] Cloud Pull performs a Full Published Pull by default.
- [ ] Cloud Pull uses local Client Adapters to create agent-client-specific Exported Skills.
- [ ] Cloud Pull writes only to explicitly configured Export Targets.
- [ ] Cloud Pull can be limited to one target for a single run.
- [ ] Missing Export Target configuration fails with a clear error rather than guessing local directories.
- [ ] Cloud Pull records written files in a machine-local Pull Manifest.
- [ ] Cloud Pull updates manifest-managed files on later runs.
- [ ] Cloud Pull removes manifest-managed files whose packages are no longer published by the Authoritative Registry.
- [ ] Cloud Pull skips and reports conflicts for existing files that are not recorded in the Pull Manifest.
- [ ] Cloud Pull supports dry-run without mutating export targets or the Pull Manifest.
- [ ] Cloud Pull reports added, updated, removed, unchanged, skipped-conflict, and error results.
- [ ] Cloud Pull supports machine-readable `--json` output.
- [ ] Cloud rollback remains a registry write operation on the Authoritative Registry, and later Cloud Pull runs reflect the rolled-back published state.
- [ ] Cloud Web UI does not run Local Sync or Adoption in cloud mode.
- [ ] Cloud Web UI does not edit machine-local Export Target configuration in cloud mode.
- [ ] Cloud Web UI guides users toward client-side Cloud Pull for local export.
- [ ] No client upload, push, project-specific pull, or Web UI skill content editing is added in this slice.
- [ ] Documentation explains cloud deployment behind Reverse Proxy Protection and backup of the Cloud Registry Store as a unit.
- [ ] `cargo fmt --check` passes.
- [ ] `cargo test --workspace` passes.
- [ ] `npm run build` passes if frontend behavior changes.

## Testing notes

Prefer the highest stable behavior seams:

- Core Cloud Pull behavior for Pull Manifest, conflict, dry-run, target limiting, and Pull Report semantics.
- Server route behavior for cloud API authentication and published canonical package reads.
- CLI behavior for `cloud pull`, configuration, token handling, dry-run, target limiting, and `--json`.
- Web Frontend behavior for hiding or disabling machine-local operations in cloud mode.

Tests should assert external behavior and reports rather than private helper structure.

## Blocked by

None - the domain model and cloud-authoritative ADR are already in place.
