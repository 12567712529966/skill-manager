# Rust MVP Implementation Stack

The MVP will use `axum` for the local HTTP server, `clap` for CLI commands, and `sqlx` for SQLite access and migrations. This stack keeps the CLI, local API, and database layer in the Rust ecosystem with well-supported libraries, while the React frontend remains a static client served by the local server.
