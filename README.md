<div align="center">
  <h1>DBX</h1>
  <p><strong>A local desktop client for relational, document, search, and key-value databases.</strong></p>

  <p>
    <img src="https://dl.dbxio.com/assets/readme-hero-20260925.png" alt="DBX main window" width="820" />
  </p>

  <p>
    <img src="https://img.shields.io/badge/PostgreSQL-4169E1?logo=postgresql&logoColor=white" alt="PostgreSQL" />
    <img src="https://img.shields.io/badge/MySQL-4479A1?logo=mysql&logoColor=white" alt="MySQL" />
    <img src="https://img.shields.io/badge/MariaDB-003545?logo=mariadb&logoColor=white" alt="MariaDB" />
    <img src="https://img.shields.io/badge/SQLite-003B57?logo=sqlite&logoColor=white" alt="SQLite" />
    <img src="https://img.shields.io/badge/SQL%20Server-CC2927?logo=microsoftsqlserver&logoColor=white" alt="SQL Server" />
    <img src="https://img.shields.io/badge/MongoDB-47A248?logo=mongodb&logoColor=white" alt="MongoDB" />
    <img src="https://img.shields.io/badge/Redis-DC382D?logo=redis&logoColor=white" alt="Redis" />
    <img src="https://img.shields.io/badge/Elasticsearch-005571?logo=elasticsearch&logoColor=white" alt="Elasticsearch" />
    <img src="https://img.shields.io/badge/ClickHouse-FFCC01?logo=clickhouse&logoColor=black" alt="ClickHouse" />
    <img src="https://img.shields.io/badge/Apache%20Kafka-231F20?logo=apachekafka&logoColor=white" alt="Apache Kafka" />
    <img src="https://img.shields.io/badge/RabbitMQ-FF6600?logo=rabbitmq&logoColor=white" alt="RabbitMQ" />
  </p>

  <p>
    <a href="https://dl.dbxio.com/assets/screenshot-light.png"><img src="https://dl.dbxio.com/assets/screenshot-light.png" alt="DBX light theme" width="395" /></a>
    <a href="https://dl.dbxio.com/assets/screenshot-dark.png"><img src="https://dl.dbxio.com/assets/screenshot-dark.png" alt="DBX dark theme" width="395" /></a>
  </p>
  <p>
    <a href="https://dl.dbxio.com/assets/screenshot-er.png"><img src="https://dl.dbxio.com/assets/screenshot-er.png" alt="DBX entity-relationship diagram" width="395" /></a>
    <a href="https://dl.dbxio.com/assets/screenshot-grid.png"><img src="https://dl.dbxio.com/assets/screenshot-grid.png" alt="DBX data grid" width="395" /></a>
  </p>
</div>

## Overview

DBX is a native desktop client to manage databases and run queries.
It runs as a single desktop application on macOS, Windows, and Linux.
DBX does not need a Java runtime, a Python environment, or a separate browser binary.

This version runs only on your local computer.
It removes all AI features, MCP servers, telemetry beacons, cloud sync, external plugins, and automatic updates.
All network traffic goes only to the database servers and SSH hosts that you add.

## Supported Databases

DBX connects directly to these database engines:

- PostgreSQL
- MySQL
- MariaDB
- SQLite
- SQL Server
- MongoDB
- Redis
- Elasticsearch
- ClickHouse
- Apache Kafka
- RabbitMQ

## Features

### Query Editor

DBX uses CodeMirror 6 for SQL queries.
You can use these editor tools:

- Show SQL syntax in color and check query diagnostics.
- Use schema-aware autocomplete for tables and columns.
- Run a full script or selected SQL statements with `Cmd+Enter`.
- Format SQL text and select from nine editor themes.
- Keep query history, saved SQL snippets, and open tabs between sessions.
- Run local `.sql` files directly against a connection.

### Data Grid

The data grid shows large query results with fast virtual scroll.
You can do these tasks in the grid:

- Change cell values in place and check the SQL preview before you save.
- Filter rows with `WHERE` clauses, `ORDER BY` rules, and `LIKE` filters.
- Sort columns, search text, resize columns, and inspect full cell content.
- Export or copy rows as CSV, JSON, Markdown, XLSX, or SQL `INSERT` statements.

### Schema Tools

DBX includes tools to inspect and compare database structure:

- **Schema browser**: inspect databases, schemas, tables, columns, indexes, foreign keys, and triggers.
- **Object browser**: inspect views, functions, procedures, and source definitions.
- **Table structure editor**: change columns and indexes, then check the SQL before you apply changes.
- **ER diagram**: show table relations as a diagram.
- **Schema diff**: compare table structures across two connections.
- **Explain plan**: show the query execution plan as a tree.
- **Field lineage**: trace column relations across queries.
- **Database search**: find database objects across large schemas.

### Data Operations

You can move, compare, and export data with these tools:

- **Table import**: load CSV and Excel files into a table.
- **Data transfer**: copy tables and rows from one database to another.
- **Database export**: create a full database dump.
- **Data compare**: compare rows between two tables and check the sync SQL.
- **Connection import**: import saved connection profiles from DBeaver or Navicat.

### Specialized Browsers

- **Redis browser**: search keys by pattern, run commands, change TTL values, and inspect String, Hash, List, Set, ZSet, and Stream data.
- **MongoDB browser**: create, read, update, and delete documents with pagination, and connect with replica set URLs.
- **Message queue console**: inspect topics, queues, consumer groups, and messages on Apache Kafka and RabbitMQ.

### Security and Connectivity

DBX protects connection credentials and network links:

- **OS credential store**: DBX encrypts saved passwords and SSH keys with macOS Keychain, Windows Credential Manager, or Linux Secret Service.
- **SSH tunnel**: connect to private database hosts through SSH with key or password authentication.
- **Content Security Policy**: the interface blocks external scripts, remote assets, and outbound beacons.
- **Encrypted backup**: export and import connection profiles with a passphrase.
- **Destructive action guard**: DBX shows a confirmation dialog before it runs destructive operations.
- **Connection stability**: DBX reconnects automatically after a network drop and marks connections by color.

## Prerequisites

Install these tools before you build DBX from source:

- [Node.js](https://nodejs.org/) 22.13.0 or newer
- [pnpm](https://pnpm.io/) 10.34.7
- [Rust](https://www.rust-lang.org/tools/install) 1.88 or newer

### System Dependencies

- **macOS**: macOS does not need extra system packages.
- **Windows**: Windows does not need extra system packages.
- **NixOS**: refer to [README-NIX.md](README-NIX.md).
- **Ubuntu and Debian**: run this command to install the system libraries:

```bash
sudo apt-get install -y libwebkit2gtk-4.1-dev libgtk-3-dev libappindicator3-dev librsvg2-dev patchelf libssl-dev
```

## Build and Run

Use the Makefile targets to build, test, and package DBX.

1. Install the workspace dependencies:

```bash
make install
```

2. Start the desktop application in development mode:

```bash
make dev
```

3. Check Rust compilation and build the frontend bundle:

```bash
make check
```

4. Run the security audit to make sure zero third-party URLs or beacons exist:

```bash
make audit
```

5. Build the release desktop installer:

```bash
make package
```

DBX writes the release files to `target/release/bundle/`.

On macOS, run this command to build and install DBX to `/Applications/DBX.app`:

```bash
make install-app
```

For faster local builds with basic Rust optimization (`release-local`), run this command:

```bash
make install-app-fast
```

### Common Makefile Commands

| Command | Action |
| --- | --- |
| `make help` | Show all Makefile targets. |
| `make install` | Install JavaScript workspace dependencies. |
| `make dev` | Start the desktop application in development mode. |
| `make dev-ui` | Start only the Vite frontend server. |
| `make build` | Build the production frontend bundle in `dist/`. |
| `make package` | Build the release desktop package. |
| `make package-fast` | Build the local desktop package with the `release-local` profile. |
| `make install-app` | Build and install `DBX.app` to `/Applications` on macOS. |
| `make install-app-fast` | Build with `release-local` and install `DBX.app` to `/Applications` on macOS. |
| `make check` | Run `cargo check -p dbx` and build the frontend. |
| `make check-rust` | Run `cargo check -p dbx`. |
| `make check-ui` | Run the Vue and TypeScript type check. |
| `make audit` | Check source files and `dist/` for blocked third-party domains and plugins. |
| `make clean` | Remove `dist/` and Rust build files in `target/`. |

## Build Performance

This build compiles 6x to 8x faster than the original DBX workspace.
It keeps the same interface, features, and runtime speed.

The table below compares measured release build metrics on a 12-core Apple Silicon Mac with 24 GB of RAM:

| Build Metric | Original DBX | This Build | Result |
| --- | --- | --- | --- |
| Warm Rust release build (`cargo build --release`) | 18 to 24 min | 2 min 23 s | 7x to 10x faster |
| Clean macOS release install (`make clean && make install-app`) | 30 to 40 min | ~5 min | 6x to 8x faster |
| Desktop shell crate (`src-tauri`) release compile | 8 to 11 min | 32 s | 15x to 20x faster |
| Core crate (`dbx-core`) release compile | 7 to 9 min | 70 s | 6x to 7.5x faster |
| Desktop shell artifact (`libdbx_lib.rlib`) | 97 to 366 MB | 40 MB | 2.4x to 9x smaller |
| Core artifact (`libdbx_core.rlib`) | 124 to 209 MB | 68 MB | 2x to 3x smaller |
| Clean `target/release/` cache size | 16 to 27 GB | 5.9 GB | 3x to 4.5x smaller |

The final installed macOS application (`DBX.app`) is 95 MB, including the embedded production frontend.

Five architecture changes cause this speed increase:

- **Parallel Tauri command crates**: DBX moves 467 Tauri commands out of `src-tauri` into six sibling crates (`dbx-tauri-query`, `dbx-tauri-redis`, `dbx-tauri-document`, `dbx-tauri-admin`, `dbx-tauri-data`, and `dbx-tauri-workspace`). Each crate uses a type-erased router (`Box<dyn Fn>`), so `src-tauri` does not compile those commands again.
- **Smaller `dbx-core` crate**: DBX moves ~31,000 lines of Nacos, MQ, and MQTT code into `dbx-admin` below `dbx-core`. It also moves ~108,000 lines of transfer, import, export, and backup code into `dbx-data` above `dbx-core`. Cargo compiles these crates in parallel across all CPU cores.
- **Pure-Rust default TLS**: DBX puts vendored OpenSSL behind the optional `postgres-legacy-tls` feature and uses `rustls` by default. Standard builds compile zero OpenSSL C source files.
- **Fewer direct dependencies**: DBX removes unused direct crates from `src-tauri` and moves data-only crates (`calamine`, `chrono-tz`, `minijinja`, `rayon`, and others) out of `dbx-core`.
- **Fast local release profile**: `Cargo.toml` adds `[profile.release-local]` (`opt-level = 1`, `codegen-units = 64`) for fast daily builds with `make install-app-fast`.

## Tech Stack

| Layer | Technology |
| --- | --- |
| Framework | [Tauri 2](https://tauri.app/) |
| Frontend | [Vue 3](https://vuejs.org/) and TypeScript |
| User Interface | [shadcn-vue](https://www.shadcn-vue.com/) and Tailwind CSS |
| Editor | [CodeMirror 6](https://codemirror.net/) |
| Backend | Rust with [sqlx](https://github.com/launchbadge/sqlx), [tiberius](https://github.com/prisma/tiberius), [redis-rs](https://github.com/redis-rs/redis-rs), and [mongodb](https://github.com/mongodb/mongo-rust-driver) |

## Contributors

<a href="https://github.com/nvkhuy">
  <img src="https://github.com/nvkhuy.png?size=80" alt="nvkhuy" width="80" />
</a>

- [nvkhuy](https://github.com/nvkhuy)

## License

This project uses the [Apache-2.0](LICENSE) license.
