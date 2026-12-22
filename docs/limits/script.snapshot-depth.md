# `script.snapshot-depth`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `script.snapshot-depth` | 64 list levels | `crates/ferroan-scripting/src/executor.cpp` | hard | no | The shim's parser refuses a value nested past 64 list levels before it recurses further, so a hostile blob cannot drive the parse's recursion past the bound; the refusal is a bound hit and not a malformed blob — the bytes that follow are well formed — and the readout's observed value is the depth the blob nested to. A decoded migration stream cannot nest that deep: the codec's walk bounds list paths to 64 (`yengine.migrate-depth`), so the bound guards a blob handed to the engine boundary that did not come through the codec. The encoder's own nesting refusal is the same count; the shim accepts exactly what the encoder can emit. |
