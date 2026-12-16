# `griduser.cache-entries`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `griduser.cache-entries` | 4096 entries | `crates/ferroan-services/src/griduser/service.rs` | hard | no | There is no entry cap. An entry, including a miss, lasts 300 seconds. A sweep about every 100 seconds drops entries that have reached that age, so one can still be served for a while after it. Ferroan drops every expired entry on the next cache use. A new key past 4096 drops the soonest entry and the next read of that key comes from the store. |
