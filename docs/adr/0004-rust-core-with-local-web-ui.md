# Rust Core With Local Web UI

The MVP will use Rust for the CLI and shared registry core, with SQLite as the primary metadata store, and will ship a local Web UI in the first release through `skillmgr serve`. This keeps package installation, search, versioning, and sync rules in one implementation while still giving users a visual management surface from the start, without taking on desktop application packaging in the first release.
