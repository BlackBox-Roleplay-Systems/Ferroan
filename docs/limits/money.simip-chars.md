# `money.simip-chars`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `money.simip-chars` | 64 characters | `crates/ferroan-money/src/limits.rs` (`check_width`), `crates/ferroan-money/src/userinfo.rs` (`add_user_info`, `update_user_info`) | hard | no | No matching cap. `userinfo.simip` is `varchar(64)` at `MySQLMoneyManager.cs` 337, and both `addUserInfo` 1621-1657 and `updateUserInfo` 1703-1722 bind `UserInfo.SimIP` at any length. This is the one money column the wire carries an address into: a caller that supplies a value from outside the grid reaches it, so the bound is worth having. The count is characters, and 64 covers an IPv6 literal with a scope id; the readout's observed value is the length that broke the width. |
