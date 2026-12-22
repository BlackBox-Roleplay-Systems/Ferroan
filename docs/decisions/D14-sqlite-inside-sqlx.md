# D14

| # | Decision | Chosen | Notes |
| --- | --- | --- | --- |
| D14 | SQLite inside sqlx | `ferroan-db` links `libsqlite3-sys` with SQLite bundled, so the SQLite driver builds on Linux, Windows and macOS without a system package. MySQL and PostgreSQL use sqlx's Rust protocol code and add no native library | This is the database driver named in D6. It does not loosen D8: Jolt and SLua remain the only native libraries in the physics and scripting crates. `ring`, which rustls uses, is D16 |
