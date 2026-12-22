# `script.conformance-result`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `script.conformance-result` | 4,096 bytes | `crates/ferroan-scripting/src/executor.rs` | hard | no | The pinned conformance suite compares the script's returned string and has no length cap. The script controls that length, so Ferroan's test-only conformance host (P4.28a1, the `conformance` feature) enforces the cap before the host copy: an overlong value is never copied, the shim reports its full length, and the caller refuses it. The readout's observed value is that full length. The cap bounds the value's whole length, bytes past an embedded NUL that the pinned compare never reads included. |
