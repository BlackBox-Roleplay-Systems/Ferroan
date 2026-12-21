# `oar.owner-lookups`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `oar.owner-lookups` | 65,536 entries in each of the account, group and alias caches of one OAR load. The account and group caches start with the zero id, so they take 65,535 new ids | `crates/ferroan-scene/src/oar_owners.rs` | soft | no | `ArchiveReadRequest`'s `m_validUserUuids`, `m_validGroupUuids` and `m_userAliases` have no bound. Pin8 asks about each id once per load and reuses that answer, even a failed call's, for every part. Past the bound Ferroan stops remembering new ids, reports a drop, and asks again each time such an id appears. The answers stay the same only while the services answer consistently. The calls repeat, so their count and order differ. The absent-alias warning is still written once per id, while a second set of the same size has room. |
