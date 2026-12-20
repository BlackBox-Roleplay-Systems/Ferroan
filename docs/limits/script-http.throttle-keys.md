# `script-http.throttle-keys`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `script-http.throttle-keys` | 4,096 prim ids or owner ids | `crates/ferroan-region/src/script_http.rs` | hard | no | Each throttle map grows with every new id. When a map is full, a new key first drops buckets that `CheckThrottle` would reset to `burst - 1`. Ferroan refuses the key only when the map is still full, and reports that refusal. |
