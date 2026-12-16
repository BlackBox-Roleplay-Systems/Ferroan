# `bot.login-redirects`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `bot.login-redirects` | 5 redirects | `tools/bot/src/login.rs` | hard | no | libopenmetaverse `Login.cs` follows `indeterminate` replies with no count. The bot follows `next_url` only on the same scheme, host and port, at most five times, and then fails the login. Tranquillity does not send `indeterminate`. |
