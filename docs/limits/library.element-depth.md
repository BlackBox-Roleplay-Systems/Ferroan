# `library.element-depth`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `library.element-depth` | 64 elements | `crates/ferroan-services/src/library.rs` | hard | no | The pin's reader has no depth cap. The file-byte allowance bounds the file, not the nesting: every open element holds a record far larger than the start tag that opened it, so 2 MiB of unclosed 3-byte tags would otherwise stack about 700,000 records from the allowance. A document nesting unclosed elements past this depth is refused. |
