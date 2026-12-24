# `money.avatar-chars`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `money.avatar-chars` | 50 characters | `crates/ferroan-money/src/limits.rs` (`check_width`), `crates/ferroan-money/src/userinfo.rs` (`add_user_info`) | hard | no | No matching cap. `userinfo.avatar` is `varchar(50)` at `MySQLMoneyManager.cs` 338, and `addUserInfo` 1621-1657 binds `UserInfo.Avatar` at any length. `updateUserInfo` 1703-1722 never writes the column, so the bound sits on the insert alone. The pin's own null guard on `Avatar` (1628) has no counterpart in a `String` field and is recorded under `docs/tranquillity-bugs/`; a caller that wants it tests `avatar` itself. The count is characters: the table is `DEFAULT CHARSET=utf8`. |
