# `bot.dropped-notices`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `bot.dropped-notices` | 4096 notices | `tools/bot/src/circuit.rs` | soft | no | No matching list. Each reliable packet the bot gave up on is reported through `Circuit::take_dropped`; a consumer that does not drain them loses the oldest. Retry accounting and new sends are unaffected. |
