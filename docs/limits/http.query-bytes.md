# `http.query-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `http.query-bytes` | 1 MiB | `crates/ferroan-http/src/query.rs`, `xtask/src/form_compare.rs`, `xtask/src/grid.rs`, `xtask/src/avatar_live.rs`. The avatar live compare refuses a response, or a declared content length, past this size, and checks the declared body as bytes before it is decoded as UTF-8 | hard | no | Query strings are not capped. The service compare also stops a docker or sqlite3 read, a service log, and the saved C# hop grid-user row, at this size. A mismatch excerpt keeps the first 2,000 bytes on a character boundary. A log excerpt keeps the last 2,000 bytes on a character boundary. |
