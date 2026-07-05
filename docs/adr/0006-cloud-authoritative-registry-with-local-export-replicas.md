# Cloud Authoritative Registry With Local Export Replicas

The registry will support a deployment mode where one Linux server hosts the authoritative registry data directory and Web UI, while user machines consume published skills through local export replicas.

This preserves the existing local sync model for agent clients: Codex and Claude still read local `SKILL.md` files from their configured skill directories. The change is that registry management operations such as install, publish, rollback, search, and Web UI edits happen against one cloud-hosted registry store instead of multiple independent local registry stores.

The main alternative was peer-style synchronization, where every computer keeps its own SQLite registry and package snapshot directory, then synchronizes bidirectionally. That would require conflict detection, merge semantics, distributed locking, and recovery rules that the current storage model does not provide.

The cloud-authoritative model keeps the first cloud deployment executable with the current architecture: run `skillmgr serve` on the server with a persistent `--data-dir`, protect it behind SSH/VPN/reverse proxy authentication, and add a client-side pull/export workflow for each machine. Full multi-writer or offline registry editing can be designed later as a separate feature.

The client-side workflow will fetch published skill packages over the HTTP API and export them to each machine's configured agent-client directories. It will not copy the cloud data directory, SQLite database, cloud `config.toml`, or cloud sync manifest. Each machine keeps its own pull manifest so repeated pulls can update managed files while preserving unmanaged local files.

The cloud service must not be exposed as a bare unauthenticated public listener. The deployment should use HTTPS reverse proxy protection, and the application should also support API token authentication for remote pull and management API access.

The first implementation targets a single-operator deployment rather than a multi-user hosted product. It will use one API token supplied through server environment configuration, with local clients passing the token through an environment variable or machine-local configuration.

Local pull should support both explicit command flags and a machine-local pull configuration. It should also provide a dry-run mode that reports files to add, update, remove, or skip due to conflicts before mutating local agent-client skill directories. When a previously pulled managed file no longer appears in the cloud registry response, local pull may remove it, but only if it is still recorded in the local pull manifest.

Project-specific pull based on project registry declarations is intentionally deferred. The first cloud pull exports all published skill packages.

The initial server deployment will run the release binary under systemd with the cloud registry store in `/var/lib/skillmgr`, bind the application server to `127.0.0.1`, and expose it through the operator's existing Nginx reverse proxy. The cloud Web UI should not perform machine-local export operations such as sync or adoption; those remain local-client pull/export responsibilities.

Cloud registry data should be backed up as a unit. Operational runbooks should back up `/var/lib/skillmgr` before application upgrades and keep recurring backups of the SQLite database, configuration, snapshots, and manifests.
