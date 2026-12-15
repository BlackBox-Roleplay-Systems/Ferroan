# `region.entity-updates`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `region.entity-updates` | 104,096 waiting updates per viewer | `crates/ferroan-scene/src/entity_queue.rs` | hard | no | `PriorityQueue` grows without a bound, one waiting update per local id. A second update for that id merges flags and keeps the first entry order. The bound is `region.objects` plus 4,096, so a full region of prims still leaves room for agents. Ferroan refuses a new local id past that when the update is not a kill and its priority is above 1 ([D56](../DECISIONS.md)). A kill, a priority 0 update and a priority 1 update displace the newest lowest-priority ordinary entry, or are kept past the bound when every waiting update is one of those. A merge into an id that is already waiting still applies. Refused new entries increment the refusal counter and displaced entries increment the drop counter. |
