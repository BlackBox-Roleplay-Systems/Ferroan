# `otlp.endpoint-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `otlp.endpoint-bytes` | 2048 bytes | `crates/ferroan-log/src/otlp.rs`, `crates/ferroan-log/src/lib.rs` | hard | no | There is no OTLP export in C#. The whitespace-trimmed URL, including trailing slashes, is the value settings retains. Its byte length is checked before those slashes are removed and before the URL, the host or the path is copied. A longer value is refused. The resolver keeps only the first returned address. |
