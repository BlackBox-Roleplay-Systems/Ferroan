# `library.entity-depth`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `library.entity-depth` | 64 | `crates/ferroan-services/src/library.rs` | hard | no | The pin's reader has no depth cap and a reference cycle exhausts its stack. An entity value nested past this depth is refused. |
