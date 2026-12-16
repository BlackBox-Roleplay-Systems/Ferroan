# `region.cap-body-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `region.cap-body-bytes` | 8 MiB | `crates/ferroan-client/src/caps.rs` | hard | no | Every capability POST other than the seed, and a JSON-RPC POST to the caps listener's `/` (route `json-rpc`), is read up to 8 MiB. A mesh fee carries the whole model, and most worn mesh is past 64 KiB. C# reads that body, including the fee map, up to 250 MiB. Ferroan refuses a larger capability body. The offer still shortens the name to 64 characters and the description to 128 when it is accepted. The live uploads scenario sends a short offer. [D67](../DECISIONS.md). |
