# `groups.notice-reply-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `groups.notice-reply-bytes` | 4,096 bytes | `crates/ferroan-services/src/groups/change_notice.rs` | hard | no | No matching cap. `GroupsChangeNotifier.Post` (Pin10 `7dbaf74dd6`, `GroupsChangeNotice.cs` 279-284) posts a change notice and answers `true` only when the reply text is `OK`, reading the reply whole (`WebUtil.cs` 1280-1286, `ReadToEnd`). A reply past 4,096 bytes is not `OK`, so Ferroan tests each chunk against the remaining allowance before copying it and stops the read at the bound — the copy never crosses it — answering the same `false` the pin's compare would and reporting the hit with the length that crossed; the bound changes no answer the pin gives and keeps the copy bounded. |
