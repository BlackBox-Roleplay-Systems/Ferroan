# `library.element-attrs`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `library.element-attrs` | 256 attributes | `crates/ferroan-services/src/library.rs` | hard | no | The pin's reader has no cap on the attributes one start tag carries, xmlns declarations included. The file-byte allowance bounds the file, not the count: 260,000 tiny attributes fit on one tag of a 2.08 MB file, and the duplicate scan every attribute carried over the stored ones grew with the square of the count — 2.0 s at 32k attributes, 8.1 s at 65k, 32.6 s at 131k and 127.6 s at 260k on the debug build. A start tag holding more than this many attributes is refused. The pin loads such a file (probe: attrs-300-distinct); the shipped library files of the pin carry at most two attributes per tag. |
