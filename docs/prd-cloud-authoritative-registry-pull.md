## Problem Statement

The Agent Skill Registry currently works as a local-first registry: each machine can manage its own Local Registry Store, publish packages, and sync published skills into local Codex and Claude export targets. That works for one machine, but it creates a coordination problem when one operator wants a single Authoritative Registry shared across multiple machines.

The user needs one cloud-hosted registry to own Registry Write Operations such as install, publish, rollback, metadata changes, search, and Web UI management, while each client machine remains a Local Export Replica that only consumes published skills through Cloud Pull. The system must preserve the local-file loading model used by agent clients without copying the cloud SQLite database, cloud configuration, snapshots directory, or cloud sync manifest onto client machines.

## Solution

Add a cloud deployment mode for `skillmgr serve` where a Cloud Registry Store acts as the Authoritative Registry and exposes authenticated registry APIs and a Cloud Web UI. Client machines will use a new Cloud Pull workflow to fetch Published Skill Versions from that Authoritative Registry and materialize Exported Skills into explicitly configured local Export Targets.

The first Cloud Pull workflow is a Full Published Pull: it exports every published package from the Authoritative Registry to the client machine's configured targets. It uses local Client Adapters to create agent-client-specific files from canonical package data. It records a machine-local Pull Manifest so future pulls can update or remove managed files while preserving Unmanaged Local Files.

Cloud mode must be protected by Cloud API Authentication. The first authentication model is Single-Token Cloud Authentication: one server-configured token authorizes registry management and cloud pull requests. Reverse Proxy Protection remains expected for production deployment, but the application must not leave `/api/*` unauthenticated in cloud mode.

## User Stories

1. As a registry operator, I want one Authoritative Registry, so that package lifecycle decisions do not diverge across my machines.
2. As a registry operator, I want Registry Write Operations to happen on the cloud registry, so that install, publish, rollback, and metadata changes have one source of truth.
3. As a registry operator, I want client machines to use Cloud Pull, so that they can consume published skills without editing the registry.
4. As a registry operator, I want Cloud Pull to export every Published Skill Version in the first release, so that the workflow is predictable and does not depend on project-specific selection.
5. As a registry operator, I want Draft Skill Versions to remain cloud management state, so that unfinished skills are not exported to agent clients.
6. As a registry operator, I want cloud rollback to happen in the Authoritative Registry, so that clients observe rollback results on their next pull.
7. As a registry operator, I want client machines to keep their own Pull Manifest, so that each machine can safely update its own local files.
8. As a registry operator, I want Cloud Pull to skip Unmanaged Local Files, so that existing local skills are never overwritten accidentally.
9. As a registry operator, I want Cloud Pull to remove manifest-managed files whose packages are no longer published, so that Local Export Replicas converge with the cloud published set.
10. As a registry operator, I want Cloud Pull to support dry-run, so that I can preview add, update, remove, and conflict actions before mutating local export targets.
11. As a registry operator, I want Cloud Pull to produce a Pull Report, so that I can understand exactly what changed.
12. As a registry operator, I want a machine-readable Pull Report, so that scripts and scheduled jobs can detect conflicts or errors.
13. As a registry operator, I want a human-readable Pull Report by default, so that manual pulls are easy to inspect.
14. As a registry operator, I want Machine-Local Pull Configuration, so that each client machine can store its server URL and Export Targets independently.
15. As a registry operator, I want command-line flags to override pull configuration for one run, so that I can test or repair one machine without rewriting saved configuration.
16. As a registry operator, I want Cloud Pull to write only to explicitly configured Export Targets, so that target discovery never silently mutates directories.
17. As a registry operator, I want to limit one pull run to a single target, so that I can update Codex or Claude independently when needed.
18. As a registry operator, I want the cloud server to return canonical package data, so that local Client Adapters remain responsible for agent-client-specific materialization.
19. As a registry operator, I want the cloud server not to know my local export paths, so that machine-local configuration remains local.
20. As a registry operator, I want one `skillmgr serve` binary with Registry Serving Modes, so that local and cloud deployment share the same implementation.
21. As a registry operator, I want local mode to keep the current loopback-friendly behavior, so that existing local workflows keep working.
22. As a registry operator, I want cloud mode to require Cloud API Authentication for registry APIs, so that remote API access is not accidentally public.
23. As a registry operator, I want Single-Token Cloud Authentication in the first release, so that deployment stays simple for a single-operator registry.
24. As a registry operator, I want token configuration through server environment or machine-local configuration, so that credentials do not need to live in project files.
25. As a registry operator, I want the Cloud Web UI to manage the Authoritative Registry, so that I can install, publish, rollback, search, and inspect packages from a browser.
26. As a registry operator, I want the Cloud Web UI not to run Local Sync or Adoption, so that the cloud interface does not pretend it can mutate my client machine's Codex or Claude directories.
27. As a registry operator, I want Export Target configuration to remain machine-local, so that the cloud UI does not store paths that only make sense on one client.
28. As a registry operator, I want the cloud UI to guide me toward `skillmgr cloud pull` for local export, so that the management boundary is obvious.
29. As a registry operator, I want remote API reads and writes to use the same authentication boundary, so that older registry endpoints cannot bypass cloud protection.
30. As a registry operator, I want the cloud deployment to bind behind Reverse Proxy Protection, so that HTTPS and outer access control can be handled by existing infrastructure.
31. As a registry operator, I want cloud data backups to treat the Cloud Registry Store as a unit, so that package metadata, snapshots, configuration, and manifests are recoverable together.
32. As a registry operator, I want no peer-style synchronization in the first release, so that the system avoids merge conflicts, distributed locks, and offline edit replay.
33. As a registry operator, I want no client upload or push command in the first release, so that client machines stay consumers rather than registry editors.
34. As a registry operator, I want no Cloud Web UI skill content editor in the first release, so that cloud deployment does not become an online IDE before lifecycle and pull are stable.
35. As an agent client user, I want Codex and Claude to continue reading local skill files, so that existing agent runtime behavior does not need to change.
36. As an automation author, I want non-zero failures or conflicts to be represented in JSON output, so that scheduled pulls can alert or stop safely.

## Implementation Decisions

- Add a Registry Serving Mode concept to the server. Local mode preserves current loopback behavior. Cloud mode uses the same server binary but changes authentication and machine-local operation availability.
- In cloud Registry Serving Mode, registry APIs require Cloud API Authentication. Static Web UI assets may still be protected by the reverse proxy, but `/api/*` must not be left open in cloud mode.
- Implement Single-Token Cloud Authentication for the first release. The server token is configured outside project-tracked files, and remote clients pass the token through environment or machine-local configuration.
- Keep the Cloud Registry Store as the only writable registry store in cloud deployment mode. Registry Write Operations remain server-side operations against that store.
- Do not copy the cloud data directory, SQLite database, snapshots, cloud configuration, or cloud sync manifest to clients.
- Add a Cloud Pull workflow to the CLI. The default command exports all Published Skill Versions from the Authoritative Registry to the machine's configured Export Targets.
- Cloud Pull fetches canonical package data and uses local Client Adapters to create Exported Skills. The server does not generate target-machine-specific output paths.
- Cloud Pull ignores Draft Skill Versions.
- Cloud Pull uses Machine-Local Pull Configuration for server URL, token source, and Export Targets. Command flags may override this configuration for a single run.
- Cloud Pull writes only to explicitly configured Export Targets. Target Discovery may suggest paths but must not cause implicit writes.
- Cloud Pull may be limited to one target for a single run.
- Add a Pull Manifest that belongs to one client machine. It records files written by Cloud Pull and is not shared from the Cloud Registry Store.
- Cloud Pull may update or remove files recorded in the Pull Manifest, including files whose package is no longer published by the Authoritative Registry.
- Cloud Pull must skip and report conflicts for target files that exist but are not recorded in the Pull Manifest.
- Cloud Pull supports dry-run and reports planned adds, updates, removals, unchanged files, skipped conflicts, and errors.
- Cloud Pull supports both human-readable output and `--json` output.
- Cloud rollback remains a Registry Write Operation on the Authoritative Registry. Client machines observe rollback through later Cloud Pull runs.
- The Cloud Web UI should manage registry lifecycle operations but should not perform Machine-Local Export Operations such as Local Sync, Adoption, or Export Target editing.
- In cloud mode, the Web UI should hide or disable Local Sync, Adoption, and local Export Target controls, and should point users toward the client-side Cloud Pull workflow.
- Do not add client-side upload or push as part of this release.
- Do not add skill content editing to the Cloud Web UI as part of this release.
- Do not add project-specific pull or Project Registry Declaration filtering as part of this release.
- Operational docs should describe binding the server behind Reverse Proxy Protection and backing up the Cloud Registry Store as a unit.

## Testing Decisions

- Test the feature at the highest behavior seams: Cloud Pull behavior in the shared core, authenticated cloud API behavior in the server, and CLI command behavior for user-facing flags/output.
- Core tests should verify Pull Manifest semantics, including add, update, remove, unchanged, dry-run, target limiting, and skip-conflict behavior. These tests should assert external Pull Report behavior rather than internal helper details.
- Core tests should verify that Draft Skill Versions are not exported by Cloud Pull and that removed published packages remove only manifest-managed files.
- Server tests should verify that cloud Registry Serving Mode token-gates `/api/*`, including existing registry endpoints, not only new cloud endpoints.
- Server tests should verify that local Registry Serving Mode preserves existing unauthenticated loopback-style behavior.
- Server tests should verify that Cloud Pull API responses expose published canonical package data and do not include machine-local export target state.
- CLI tests or representative command verification should cover `cloud pull`, dry-run, `--json`, target limiting, missing target configuration, missing token, and conflict reporting.
- Web Frontend verification should cover cloud mode hiding or disabling Local Sync, Adoption, and Export Target editing while preserving registry management actions.
- Existing Rust tests for publish, rollback, sync, adoption, settings, and server routes are relevant prior art and should stay green.
- `cargo fmt --check` and `cargo test --workspace` are required after Rust changes.
- `npm run build` is required after Web Frontend changes.
- A representative manual verification should initialize a throwaway cloud registry, publish at least one skill, run Cloud Pull into throwaway Codex or Claude target directories, then confirm the Pull Report and written files.

## Out of Scope

- Peer-style bidirectional synchronization between local registry stores.
- Multi-writer conflict resolution.
- Offline registry editing with later replay.
- Client-side upload, push, or add-to-cloud commands.
- Project-specific pull based on Project Registry Declarations.
- Pulling Draft Skill Versions.
- Copying the cloud data directory, SQLite database, snapshots, cloud configuration, or cloud sync manifest to clients.
- Multi-user accounts, role-based access control, per-user audit logs, or read-only tokens.
- Cloud Web UI skill content editing.
- Server-side LLM summary generation or semantic indexing changes.
- New package lifecycle states.
- Changing Codex or Claude runtime loading behavior.
- Replacing Reverse Proxy Protection with an in-app public hosting solution.

## Further Notes

This PRD follows the domain language in the Agent Skill Registry context and the decision recorded in the cloud-authoritative registry ADR. The first implementation should preserve the core local-first integration principle: agent clients continue to consume local files, while the registry source of truth can move to a cloud-hosted Authoritative Registry.

The strongest product boundary is that client machines are consumers through Cloud Pull, not independent registry editors. That boundary is what keeps the first cloud deployment small enough to implement without distributed synchronization.
