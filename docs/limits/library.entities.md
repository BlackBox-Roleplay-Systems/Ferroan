# `library.entities`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `library.entities` | 1,024 | `crates/ferroan-services/src/library.rs` | hard | no | The pin's reader does not cap the entities one document's DOCTYPE subset declares; the file-byte allowance bounds them by size. A subset that stores more than this is refused. |
