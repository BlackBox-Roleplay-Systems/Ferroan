# `otlp.host-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `otlp.host-bytes` | 253 bytes | `crates/ferroan-log/src/otlp.rs` | hard | no | There is no OTLP export in C#. A DNS name is at most 253 bytes (RFC 1035). One final root dot is not counted and is kept for the lookup, so a 254-byte name that ends in `.` is still looked up. A longer name, including 254 bytes with no final dot, is refused before it is looked up. |
