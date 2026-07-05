# Agent Skill Registry

This context defines a platform for managing skills shared by Codex and Claude. It exists to make skill discovery, classification, versioning, and local synchronization consistent across agent clients.

## Language

**Agent Skill Registry**:
The authoritative system of record for skills shared by multiple agent clients.
_Avoid_: Skill manager, prompt library

**Skill**:
A reusable instruction package that an agent can discover and apply to a task.
_Avoid_: Prompt, plugin

**Installable Package**:
A registry-managed unit that can be installed, versioned, classified, searched, and synchronized.
_Avoid_: Skill

**Package Type**:
The kind of installable package, such as skill, MCP server, agent plugin, or template.
_Avoid_: Category

**MVP Package Type**:
A package type fully supported by the first release.
_Avoid_: Roadmap item

**Category**:
A single primary grouping used to organize skills for navigation and governance.
_Avoid_: Folder, collection

**Tag**:
A secondary label used for search, filtering, and cross-cutting classification.
_Avoid_: Category

**Canonical Skill Format**:
The platform-owned source format from which agent-client-specific skill files are generated.
_Avoid_: Codex format, Claude format

**Exported Skill**:
A client-specific materialization of a skill generated from the canonical format.
_Avoid_: Source skill

**Client Adapter**:
A client-specific export rule or override that adapts canonical package content to one agent client.
_Avoid_: Forked skill

**Agent Client**:
A local AI coding assistant runtime that consumes skills.
_Avoid_: Bot, model

**Local Sync**:
The process of materializing registry-managed skills into local directories that agent clients can load.
_Avoid_: Remote-only retrieval

**Skill Installation**:
The process of importing an installable package from an external source into the registry.
_Avoid_: Agent-specific install

**Local Package Add**:
The process of adding a locally authored canonical package directory to the registry as a draft.
_Avoid_: Skill Installation

**User-Level Skill**:
A skill made available across a user's projects.
_Avoid_: Global skill

**Project-Level Skill**:
A skill made available within one project or repository.
_Avoid_: Repo skill

**Skill Override**:
An explicit project-level replacement for another skill with the same intended role.
_Avoid_: Shadowing, implicit override

**Draft Skill Version**:
An editable skill version that is not synchronized by default.
_Avoid_: Current version

**Published Skill Version**:
An immutable skill version eligible for synchronization and pinning.
_Avoid_: Editable release

**Pinned Skill Version**:
A project-selected published version that remains fixed until explicitly changed.
_Avoid_: Floating latest

**Skill Search**:
The process of finding relevant published skills through filtering, mixed retrieval, and ranking.
_Avoid_: Vector search

**Hard Filter**:
A mandatory eligibility constraint applied before relevance ranking.
_Avoid_: Ranking signal

**Behavior Signal**:
Observed usage evidence used to improve skill ranking.
_Avoid_: Popularity

**Unrestricted Skill Content**:
Skill content that may include instructions, scripts, commands, or tool configuration without a declared permission model.
_Avoid_: Permissioned skill

**External Skill Source**:
A non-registry location from which installable packages can be installed.
_Avoid_: Local skill directory

**Imported Package Snapshot**:
A registry-owned copy of an external package captured at a specific upstream revision.
_Avoid_: Live upstream reference

**Upstream Reference**:
Metadata that records where an imported package came from.
_Avoid_: Source of truth

**Managed Local File**:
A local exported file tracked by the registry sync manifest.
_Avoid_: Any local file

**Unmanaged Local File**:
A local file not tracked by the registry sync manifest.
_Avoid_: Orphan to delete

**Adoption**:
The first-time migration process that imports existing local agent files into the registry or explicitly leaves them unmanaged.
_Avoid_: Automatic takeover

**CLI-First Platform**:
A platform whose primary workflows are exposed through command-line commands.
_Avoid_: Web-only platform

**Local Web UI**:
A browser-based management interface backed by the local registry.
_Avoid_: Deferred UI, Cloud SaaS

**Skill Operations Workbench**:
The desired product posture for the Local Web UI: a task-focused workspace for importing, understanding, publishing, syncing, and checking skills in batches.
_Avoid_: Form dashboard, static package viewer

**Batch Skill Management**:
The primary Web UI workflow where a user imports multiple skills, quickly understands what each skill does, selects skills to publish, syncs them to agent clients, and checks the result.
_Avoid_: One-package-at-a-time browsing

**Pinned Workbench Action Bar**:
A top-level, always-visible action area in the Skill Operations Workbench for high-frequency operations such as install, search/filter, publish selected, sync, adopt, and export target access.
_Avoid_: Tools buried below the package list

**Skill Table View**:
A dense package list optimized for scanning and batch action, with columns such as selection, name, plain-language summary, status, source/category, and version.
_Avoid_: Tall card list

**Plain-Language Skill Summary**:
A short Chinese, user-facing explanation of what a skill is for, shown before raw metadata or SKILL.md content.
_Avoid_: Raw frontmatter as the primary explanation

**Sticky Skill Detail Pane**:
A detail pane that stays visible beside the package list and keeps the selected skill's summary, metadata, and actions in view while the raw skill content scrolls independently.
_Avoid_: Page-level scrolling that separates the selected row from its details

**Workbench Usability Slice**:
The first Web UI improvement slice for the Skill Operations Workbench. It improves layout, scanning, summary, and batch actions without adding skill content editing, persisted summaries, server-side pagination, or new sync semantics.
_Avoid_: Full product redesign

**Local Web Server**:
A loopback HTTP server that exposes the local Web UI and registry API.
_Avoid_: Hosted service

**Web Frontend**:
The React, Vite, and TypeScript user interface served by the local web server.
_Avoid_: Server-rendered app

**Local API**:
A REST-style JSON API exposed by the local web server for the web frontend.
_Avoid_: GraphQL, separate backend logic

**Rust Core**:
The shared Rust implementation that owns registry storage, package operations, search, and sync behavior.
_Avoid_: CLI-only implementation

**Workspace Crate**:
A Rust crate in the project workspace with a focused responsibility.
_Avoid_: Service

**Local Registry Store**:
The local persistent storage for registry metadata and package snapshots.
_Avoid_: Cloud database

**Cloud Registry Store**:
A server-hosted registry data directory that acts as the authoritative storage for registry metadata and package snapshots.
_Avoid_: File share, backup copy

**Authoritative Registry**:
The single writeable system of record for package lifecycle, metadata, versions, and imported snapshots.
_Avoid_: Sync peer, replica

**Registry Write Operation**:
An operation that changes registry-owned package lifecycle, metadata, versions, snapshots, or search/index state.
_Avoid_: Local export, pull

**Local Export Replica**:
A machine-local materialization of published skills into agent-client export targets, derived from the authoritative registry.
_Avoid_: Local registry copy, backup registry

**Cloud Web UI**:
A browser-based management interface backed by the cloud registry store rather than a machine-local registry store.
_Avoid_: SaaS, local Web UI

**Registry Serving Mode**:
The runtime posture of the `skillmgr serve` binary, such as local mode for machine-local registry management or cloud mode for authoritative registry management.
_Avoid_: Separate product, separate daemon

**Machine-Local Export Operation**:
An operation that reads registry-managed package data and mutates files or configuration on one user's machine, such as local sync, adoption, export target configuration, or cloud pull.
_Avoid_: Cloud registry management operation

**Cloud Pull**:
The client-side process of fetching published skills from the authoritative registry over HTTP and exporting them into local agent-client targets.
_Avoid_: Data directory sync, registry clone

**Full Published Pull**:
A cloud pull mode that exports every published package from the authoritative registry to the local machine's configured agent-client targets.
_Avoid_: Project-specific pull

**Pull Manifest**:
A machine-local record of files written by cloud pull so future pulls can update managed files without overwriting unmanaged local files.
_Avoid_: Cloud sync manifest, server manifest

**Machine-Local Pull Configuration**:
Configuration stored on one client machine that tells cloud pull which authoritative registry to read from and which export targets to write.
_Avoid_: Cloud registry configuration, project registry declaration

**Pull Report**:
The human-readable or machine-readable result of a cloud pull run, including files added, updated, removed, unchanged, skipped due to conflicts, and errors.
_Avoid_: Sync log only

**Cloud API Authentication**:
The access control required before a remote client can read or mutate the cloud registry API.
_Avoid_: Public API, anonymous Web UI

**Single-Token Cloud Authentication**:
The first cloud authentication model where one server-configured token authorizes cloud registry management and cloud pull requests.
_Avoid_: User accounts, role-based access control

**Reverse Proxy Protection**:
An infrastructure-level HTTPS and authentication layer in front of the cloud web server.
_Avoid_: Bare public bind

**Project Registry Declaration**:
A project file that declares which registry-managed packages and versions apply to the project.
_Avoid_: Project registry database

**Export Target**:
A configured local path where exported package files are written for an agent client.
_Avoid_: Guessed directory

**Target Discovery**:
The process of detecting likely export targets before storing explicit configuration.
_Avoid_: Implicit sync

**Vector Backend**:
A pluggable local vector index implementation used by skill search.
_Avoid_: Search engine

**Embedding Provider**:
A configurable component that generates vectors for package search.
_Avoid_: Vector database

**Keyword-Only Search**:
Search that uses structured fields and full-text matching without semantic vectors.
_Avoid_: Broken semantic search

**Core CLI Command**:
A command required to complete the MVP registry workflow.
_Avoid_: Nice-to-have command

## Relationships

- An **Agent Skill Registry** manages many **Skills**.
- A **Skill** is one **Package Type** of **Installable Package**.
- **Skill** is the first **MVP Package Type**.
- A **Skill** belongs to exactly one **Category**.
- A **Skill** may have zero or more **Tags**.
- A **Skill** is authored in the **Canonical Skill Format**.
- An **Exported Skill** is generated from the **Canonical Skill Format** for a specific **Agent Client**.
- A **Client Adapter** may customize export details for one **Agent Client** without changing the canonical package.
- A **Skill** can be synced through **Local Sync** for one or more **Agent Clients**.
- **Local Sync** updates and removes **Managed Local Files** but does not modify **Unmanaged Local Files**.
- **Adoption** can turn existing local files into registry-managed packages.
- An **Authoritative Registry** owns **Registry Write Operations**.
- A **Local Export Replica** is derived from an **Authoritative Registry** and does not perform **Registry Write Operations**.
- The first **Cloud Pull** workflow is a **Full Published Pull** rather than a project-specific pull.
- **Cloud Pull** exports **Published Skill Versions**, not **Draft Skill Versions**.
- **Cloud Pull** fetches canonical package data from the **Authoritative Registry** and uses local **Client Adapters** to create **Exported Skills**.
- **Cloud Pull** may update or remove files recorded in the **Pull Manifest**, including files whose package is no longer published by the **Authoritative Registry**, but it reports conflicts instead of overwriting **Unmanaged Local Files**.
- **Cloud Pull** is configured by **Machine-Local Pull Configuration**, not by copying cloud registry configuration.
- **Cloud Pull** writes to explicitly configured **Export Targets** and may be limited to one target for a single run.
- A **Cloud Web UI** does not perform **Machine-Local Export Operations**.
- The same `skillmgr serve` binary can run different **Registry Serving Modes**.
- The first **Cloud API Authentication** model is **Single-Token Cloud Authentication**.
- In cloud **Registry Serving Mode**, registry APIs require **Cloud API Authentication**.
- The first cloud workflow treats client machines as consumers through **Cloud Pull**, not as upload or push sources.
- Cloud rollback is a **Registry Write Operation** on the **Authoritative Registry**; client machines observe it through later **Cloud Pull** runs.
- A **Rust Core** provides shared registry behavior for the CLI and **Local Web UI**.
- The Rust implementation is split into focused **Workspace Crates** for core behavior, CLI entrypoints, and local server behavior.
- A **CLI-First Platform** provides command-line installation, search, adoption, publishing, and synchronization workflows.
- The first release exposes **Core CLI Commands** for initialization, installation, listing, search, publishing, adoption, synchronization, status reporting, and serving the local Web UI.
- A **Local Web UI** ships in the MVP through a **Local Web Server** and manages the same local registry through the shared core.
- The **Local Web UI** should act as a **Skill Operations Workbench** for **Batch Skill Management**, not just a static viewer for one package at a time.
- The **Skill Operations Workbench** should use a **Pinned Workbench Action Bar**, **Skill Table View**, **Plain-Language Skill Summary**, and **Sticky Skill Detail Pane** as its default management layout.
- The first implementation should be a **Workbench Usability Slice**: keep existing backend behavior, do not add skill content editing, do not persist plain-language summaries, keep filtering client-side, and limit batch operations to publish and mark-draft actions that match existing APIs.
- A **Web Frontend** is built as static assets and served by the **Local Web Server**.
- A **Local API** exposes registry operations to the **Web Frontend** while reusing the **Rust Core**.
- A **Local Registry Store** keeps package metadata, versions, sync state, and imported snapshots on the user's machine.
- A **Cloud Registry Store** keeps package metadata, versions, sync state, and imported snapshots on a Linux server when using cloud deployment mode.
- An **Authoritative Registry** is the only writable registry store for cloud deployment mode.
- A **Cloud Web UI** manages the **Authoritative Registry**.
- A **Cloud Pull** reads published skill packages from the **Authoritative Registry** and writes a **Local Export Replica**.
- A **Pull Manifest** belongs to one user machine and must not be shared from the cloud registry store.
- **Cloud API Authentication** should protect both read and write cloud API access.
- **Reverse Proxy Protection** should terminate HTTPS and add an outer authentication layer before traffic reaches the cloud web server.
- A **Project Registry Declaration** records project package choices without storing the full registry in the project.
- **Target Discovery** may suggest an **Export Target**, but **Local Sync** writes only to configured export targets.
- **Skill Search** may use a **Vector Backend** for semantic retrieval.
- An **Embedding Provider** supplies vectors for semantic retrieval when configured.
- **Skill Search** falls back to **Keyword-Only Search** when no embedding provider is configured.
- **Skill Installation** imports **Installable Packages** from an **External Skill Source** into the **Agent Skill Registry**.
- **Skill Installation** creates an **Imported Package Snapshot** and stores an **Upstream Reference** when installing from an external source.
- **Local Package Add** creates a **Draft Skill Version** from a local **Canonical Skill Format** directory.
- A **Skill** may be a **User-Level Skill**, a **Project-Level Skill**, or both depending on scope.
- A **Project-Level Skill** may take precedence over a **User-Level Skill** only through a **Skill Override**.
- A **Draft Skill Version** can become a **Published Skill Version**.
- A **Published Skill Version** can be selected as a **Pinned Skill Version** for a project.
- **Skill Search** applies **Hard Filters** before keyword and semantic retrieval.
- **Behavior Signals** may rerank skills after retrieval.
- **Skills** may contain **Unrestricted Skill Content**.

## Example Dialogue

> **Dev:** "Should Codex and Claude call the platform every time they need a skill?"
> **Domain expert:** "No. The **Agent Skill Registry** is authoritative, but **Local Sync** should materialize the skills where each **Agent Client** can load them."
>
> **Dev:** "Should we store skills in Codex format and convert them for Claude?"
> **Domain expert:** "No. A **Skill** is stored in the **Canonical Skill Format** and each client receives an **Exported Skill**."
>
> **Dev:** "Can a skill sit in both frontend and code-review?"
> **Domain expert:** "No. Pick one **Category** as its home, then use **Tags** for cross-cutting discovery."
>
> **Dev:** "If a project has its own code-review skill, should it hide the user-level one?"
> **Domain expert:** "Only when it declares a **Skill Override**; otherwise the registry should report a conflict."
>
> **Dev:** "Can we edit the skill that projects are already using?"
> **Domain expert:** "Only drafts are editable. A **Published Skill Version** is immutable, and projects should use a **Pinned Skill Version** when reproducibility matters."
>
> **Dev:** "Should semantic search outrank exact skill names?"
> **Domain expert:** "No. **Skill Search** should first apply **Hard Filters**, then combine keyword and semantic retrieval, then rerank with **Behavior Signals**."
>
> **Dev:** "Should executable skill content declare permissions before sync?"
> **Domain expert:** "No. **Unrestricted Skill Content** is allowed without permission declaration."
>
> **Dev:** "Should users install skills separately into Codex and Claude?"
> **Domain expert:** "No. **Skill Installation** happens through the **Agent Skill Registry**, then **Local Sync** exports to each **Agent Client**."
>
> **Dev:** "Are plugins and skills the same thing?"
> **Domain expert:** "No. Both are **Installable Packages**, but their **Package Type** determines how they are exported and used."
>
> **Dev:** "Should synced packages pull directly from GitHub latest?"
> **Domain expert:** "No. Install from GitHub by creating an **Imported Package Snapshot** with an **Upstream Reference**; upgrades are explicit."
>
> **Dev:** "Can the registry delete existing local Codex or Claude skill files?"
> **Domain expert:** "Only after **Adoption**. After that, **Local Sync** manages **Managed Local Files** and leaves **Unmanaged Local Files** alone."
>
> **Dev:** "Can the Claude export say something different from the Codex export?"
> **Domain expert:** "Only through a **Client Adapter**. If the core behavior diverges, split it into separate packages."
>
> **Dev:** "Should the first version be a hosted web product?"
> **Domain expert:** "No. Build a **CLI-First Platform** with a **Local Web UI** because the first target is local Codex and Claude consumption."
>
> **Dev:** "Should the MVP be packaged as a desktop app?"
> **Domain expert:** "No. Serve the **Local Web UI** through a loopback **Local Web Server** first; a desktop shell can come later."
>
> **Dev:** "Should the UI use a server-rendered web framework?"
> **Domain expert:** "No. Build a static **Web Frontend** with React, Vite, and TypeScript, then serve it from the local Rust server."
>
> **Dev:** "Should the Web UI have its own backend logic?"
> **Domain expert:** "No. The **Local API** should be a thin REST-style JSON layer over the **Rust Core**."
>
> **Dev:** "Should CLI, server, and registry rules live in one crate?"
> **Domain expert:** "No. Split them into **Workspace Crates** so entrypoints stay thin and registry behavior remains shared."
>
> **Dev:** "Should we depend on one vector database forever?"
> **Domain expert:** "No. Keep the **Local Registry Store** independent and use a pluggable **Vector Backend**, with zvec as a preferred adapter if it fits."
>
> **Dev:** "Is semantic search required before the registry is usable?"
> **Domain expert:** "No. Configure an **Embedding Provider** when available; otherwise use **Keyword-Only Search**."
>
> **Dev:** "Should the first release fully install MCP servers and agent plugins?"
> **Domain expert:** "No. Make **Skill** the first **MVP Package Type**; register other package types without full install automation."
>
> **Dev:** "Should we add commands for every future package workflow now?"
> **Domain expert:** "No. Keep only **Core CLI Commands** that close the MVP install, publish, search, adopt, sync, and status loop."
>
> **Dev:** "Should each project store its own copy of the registry database?"
> **Domain expert:** "No. Keep the **Local Registry Store** in the user's application data directory and commit only a **Project Registry Declaration** when needed."
>
> **Dev:** "Can sync guess where Codex or Claude keeps skills and write there?"
> **Domain expert:** "No. **Target Discovery** can suggest paths, but **Local Sync** needs a configured **Export Target**."
>
> **Dev:** "Is adding a local package directory the same as installing a skill?"
> **Domain expert:** "No. **Local Package Add** imports a locally authored **Canonical Skill Format** directory as a **Draft Skill Version**; **Skill Installation** is reserved for importing from an **External Skill Source**."
>
> **Dev:** "Can a local package add create a published version directly?"
> **Domain expert:** "No. **Local Package Add** creates a **Draft Skill Version**; publishing is a separate lifecycle step."

## Flagged Ambiguities

- "Unified management" means registry-first governance with local synchronization as the primary consumption path, not remote-only runtime retrieval.
- "Skill format" means the platform's **Canonical Skill Format** as the source of truth; Codex and Claude formats are export targets.
- "Classification" separates **Category** for primary organization from **Tags** for multi-value search and filtering.
- "Project-level priority" means explicit **Skill Override**, not silent shadowing.
- "Current version" is ambiguous; use **Draft Skill Version**, **Published Skill Version**, or **Pinned Skill Version**.
- "Search" means filtered mixed retrieval with reranking, not vector-only lookup.
- "Skill safety" currently excludes permission declaration; this is an accepted supply-chain risk for the first design.
- "Installation" means importing into the registry first, not directly installing into one agent client.
- "Local add" means creating a draft from a local canonical package directory, not external **Skill Installation**.
- "Plugin" is not a synonym for **Skill**; both should be represented as **Installable Packages** with different **Package Types**.
- "External install" means snapshot import with upstream metadata, not a live dependency on the external repository.
- "Local ownership" is determined by the sync manifest; unmanaged files are not automatically overwritten or deleted.
- "Client-specific export" is an adapter concern; it should not become a hidden fork of the canonical package.
- "Platform" means local-first CLI plus MVP **Local Web UI**, not a cloud SaaS product.
- "Web UI" means a static **Web Frontend** served locally, not a hosted or server-rendered application.
- "Web API" means a thin local JSON layer over core behavior, not a separate product backend.
- "Rust workspace" means focused crates for core, CLI, and local server; it does not imply separate deployable services.
- "Vector storage" is an implementation choice behind **Vector Backend**, not part of the registry's domain model.
- "Semantic search" depends on an **Embedding Provider** and should degrade cleanly to **Keyword-Only Search**.
- "Package manager" scope is staged; only **Skill** is fully supported in the MVP.
- "CLI scope" is limited to the MVP **Core CLI Commands**: init, install, list, search, publish, adopt, sync, status, and serve.
- "Project-level configuration" means package declarations and pins, not a full local registry clone.
- "Export path detection" is advisory; synchronized writes require an explicit **Export Target**.
