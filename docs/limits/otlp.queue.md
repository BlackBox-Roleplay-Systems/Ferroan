# `otlp.queue`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `otlp.queue` | 256 records | `crates/ferroan-log/src/otlp.rs` | soft | no | There is no OTLP export in C#. A full queue drops the record. |
