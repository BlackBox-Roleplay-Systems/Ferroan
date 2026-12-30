# `bot.first-hour-record-rows`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `bot.first-hour-record-rows` | 256 steps | `tools/bot/src/first_hour.rs` | hard | no | The pin has no counterpart: this bounds how many steps one recording may carry. Every step of the first hour appears exactly once per run, so the bound is the step count with room for a future split; a repeated or past-the-bound row is refused rather than judged. |
