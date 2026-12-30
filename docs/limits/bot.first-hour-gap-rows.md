# `bot.first-hour-gap-rows`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `bot.first-hour-gap-rows` | 128 steps | `tools/bot/src/first_hour.rs` | hard | no | The pin has no counterpart: this bounds how many steps one expected-gap list may name. The first hour is 39 steps, so the bound is the step count with room for a future split of the same list; a line past it is refused rather than kept, and the run stops rather than judge a partial list. |
