# `db.migration-total-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `db.migration-total-bytes` | 8 MiB | `crates/ferroan-db/src/migrations.rs` | hard | no | The per-file bound does not add up: a directory at the per-file bound is 8 GiB. The pin's three resource directories hold 60 files totalling 195,639 bytes, so 8 MiB is 42 times what a real one reads (Q587). The aggregate is charged twice: against each entry's declared length before its buffer grows, and again against the bytes actually read after, because a declared length is not what every entry reports — a file under a writer, or a special file, where `metadata` reports no length. Without the second charge the per-file bound alone would let a directory of any number of entries read 1 MiB each. |
