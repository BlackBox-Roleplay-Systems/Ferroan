# `script.asset-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `script.asset-bytes` | 8,388,608 bytes | `crates/ferroan-scripting/src/executor.rs`, `crates/ferroan-scripting/src/executor.cpp` | hard | no | The restore path builds the image from the item's compiled asset, and the engine reads its header with no cap. Ferroan refuses a longer asset before the engine reads it, on the Rust caller and again inside the shim's restore entries. The readout's observed value is that length. The same count is `FERROAN_EXECUTOR_ASSET_BYTES`. |
