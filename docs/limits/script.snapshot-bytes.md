# `script.snapshot-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `script.snapshot-bytes` | 8,388,608 bytes | `crates/ferroan-scripting/src/snapshot.rs` | hard | no | The globals blob `run_snapshot_script` loads into the compiled globals has no cap in the engine. Ferroan refuses a longer blob before the call, and `snapshot_globals` refuses the append that would carry the encoded blob past the bound while it writes: the encoding inlines a shared reference the migration stream counts once, so the bound holds on the encoded length, not the stream length, and the readout's observed value is the length the blob would have. A blob at the cap is kept. The shim's parse cap is the same count, `FERROAN_EXECUTOR_SNAPSHOT_BYTES`. The shim bounds every length it parses against the bytes it was handed, and the encoder refuses a nesting past 64, which a decoded stream cannot reach (`yengine.migrate-depth`). |
