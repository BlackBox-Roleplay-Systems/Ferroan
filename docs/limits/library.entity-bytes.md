# `library.entity-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `library.entity-bytes` | 2 MiB | `crates/ferroan-services/src/library.rs` | hard | no | The pin's reader expands entities without a bound; a 2 MB expansion loads. The characters the entity values of one document contribute past this bound are refused. |
