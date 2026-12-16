# `region.parcel-info-cache`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `region.parcel-info-cache` | 1,024 entries | `crates/ferroan-scene/src/parcels/info.rs` | hard | no | No matching cap. The pin's `m_parcelInfoCache` is an `ExpiringCacheOS` built `new(10000)` (`LandManagementModule.cs` 99), and the 10000 is the purge-check interval, not a capacity: the cache is unbounded, an entry lives 30 seconds from its last touch because a lookup refreshes it without testing its expiry (`ExpiringCacheOS.cs` 296-323), and a 10-second timer purge removes expiries strictly before now while entries remain. Ferroan keeps the refresh, the strict purge and the timer cadence on the frame tick, and adds the entry cap: a new key at the cap is refused with a readout — decided before the handler copies, like the text bound's — and caches nothing, while the reply still goes out — the pin's cache never gates a reply. |
