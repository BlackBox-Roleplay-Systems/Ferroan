# `script.chunk-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `script.chunk-bytes` | 1,048,576 bytes | `crates/ferroan-scripting/src/executor.rs` | hard | no | The executor takes a sized buffer and does not cap it. Ferroan refuses a longer chunk before the call. The same count is `FERROAN_EXECUTOR_CHUNK_BYTES`. |
