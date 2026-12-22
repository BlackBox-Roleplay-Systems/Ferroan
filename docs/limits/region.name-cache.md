# `region.name-cache`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `region.name-cache` | 8,192 ids | `crates/ferroan-client/src/names.rs` | hard | no | `m_userCacheByID` (`ExpiringCacheOS`) has no entry bound. A looked-up id lasts 1,800,000 ms and an arrival 3,600,000 ms. `AddCreatorUser` stores the creator with `NOEXPIRE` until `GetUser` replaces it with the 30-minute entry. Ferroan does the same: a creator has no expiry until that lookup. A full cache drops expired entries first, then timed entries, then the lowest-key permanent entry. An OAR load with more than 8,192 creators therefore loses names, and each loss is reported under `region.name-cache`. Later lookups and arrivals keep only the slots left over. Each entry keeps at most the 254 bytes of each name the reply can carry. |
