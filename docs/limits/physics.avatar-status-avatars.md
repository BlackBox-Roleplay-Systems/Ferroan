# `physics.avatar-status-avatars`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `physics.avatar-status-avatars` | 256 avatars in one `jolt avatarstatus` report | `crates/ferroan-physics/src/avatar_status.rs` | hard | no | `AvatarStatus` copies every value of `_avatars` under the lock and caps nothing (`JoltScene.cs` 278, 813-815), so the cap is Ferroan's: 256 is the depth of the scene's own character table, which `physics.scene-characters` refuses past before a character exists, so no scene can hand the diagnostic more. A caller past the cap is refused with this id and answers no line, as `physics.metrics-regions` refuses a report past its region cap; the pin would have reported every avatar. Nothing in the region path reaches the refusal, and the four lines one avatar prints are bounded by the same 256. |
