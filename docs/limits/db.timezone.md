# `db.timezone`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `db.timezone` | 128 bytes | `crates/ferroan-db/src/connect.rs` | hard | no | Npgsql sends `Timezone=` and `PGTZ` as given. PostgreSQL accepts a fixed offset (`5.5`), a POSIX zone (`EST5EDT,M3.2.0,M11.1.0`) and a quoted abbreviation (`<+0330>-03:30`). Ferroan checks only this length before `set_config`. An empty value is not a zone. A longer `Timezone=` or `PGTZ` refuses the connection. A longer stored role, database, command-line or file value is not applied. |
