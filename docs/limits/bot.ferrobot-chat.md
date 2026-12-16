# `bot.ferrobot-chat`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `bot.ferrobot-chat` | 2 messages, 512 bytes | `xtask/src/ferrobot_chat.rs` | hard | no | The companion keeps the region's echo of its say and Ferrobot's say, one copy of each. A resend is not stored again. Any other local chat is left out. A further required message, or text past 512 bytes, is refused. The per-drive inbox cap does not apply to this vector. |
