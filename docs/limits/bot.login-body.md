# `bot.login-body`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `bot.login-body` | 8 MiB | `tools/bot/src/login.rs` | hard | no | Tranquillity does not cap its login reply. A new test account's reply, inventory skeleton included, is far smaller. The advertised length and the streamed bytes are both checked; a larger reply fails the login. |
