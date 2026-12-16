# `oar.save-asset-members`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `oar.save-asset-members` | 262,144 gathered asset ids in one saved OAR | `crates/ferroan-scene/src/oar/save.rs` | hard | no | The pin counts nothing: `UuidGatherer.GatheredUuids` is a `Dictionary<UUID, sbyte>` with no cap and `AssetsRequest.Execute` (`AssetsRequest.cs` 134–183) fetches every entry it holds, so a region whose objects reach enough assets grows the dictionary and the queue without bound. The same figure as `oar.save-members` and `oar.members`: every gathered id becomes an `assets/` member, so the asset bound is the member bound, and an archive Ferroan writes is one Ferroan's own reader accepts. Checked over the gathered ids in `check_plan` before the first header is written, so a refused save writes nothing, as `oar.save-members` does. |
