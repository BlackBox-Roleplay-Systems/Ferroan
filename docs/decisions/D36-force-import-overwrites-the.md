# D36

| # | Decision | Chosen | Notes |
| --- | --- | --- | --- |
| D36 | `force import` overwrites the hash | `FSAssetService.Store(AssetBase, bool force)` at `1d7abb8337` never reads `force`. Nobody depends on a force import that leaves the old hash. When `force` is true, Ferroan updates `hash` and `access_time` only. Name, description, type, flags and `create_time` stay. An ordinary store does not change the hash. `cargo xtask asset fsassets-cross` prints TB45 | Recorded by Q23d. Since Pin8 the pin does the same (#524, TB45) |
