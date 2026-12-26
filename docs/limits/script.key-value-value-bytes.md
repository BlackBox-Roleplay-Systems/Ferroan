# `script.key-value-value-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `script.key-value-value-bytes` | 4,095 bytes | `crates/ferroan-scripting/src/key_value.rs` | hard | no | `MAX_EXPERIENCE_VALUE_BYTES` (`LSLSystemAPI.cs` 20571 at Pin10), read by `BadKvValue` (20572) as `KvBytes(value)` — the UTF-8 byte count — on both families: the wiki form's `llCreateKeyValue` (20578) and `llUpdateKeyValue` (20612), and the SL forms' `SyncCreateKeyValue` (20446) and `SyncUpdateKeyValue` (20495), whose `-6` the wrappers fold to `0,3` (20719-20720, 20741-20742). One number and one unit, unlike the key's two rules. An empty value is legal and reads back `1,` (the pin's `AnEmptyValueReadsBackAsOneComma`), so only a length trip reports. The pin answers its own code and logs nothing; Ferroan reports the refuse beside the answer it gives. |
