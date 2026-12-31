# `bot.first-hour-record-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `bot.first-hour-record-bytes` | 65,536 bytes | `tools/bot/src/first_hour.rs` | hard | no | The pin has no counterpart: this bounds one run's recording, which the bot writes on one leg of the live harness and the comparator reads back on the other. A recording is outside input to the process that judges it, so its size is bounded before a line of it is parsed and every note inside it is cut to 240 bytes on a character boundary. The cap runs inside the read -- `Read::take` at one byte past the bound -- and not after it, so a file past the bound costs the comparator one byte over and a refusal rather than an allocation of the whole file. As with `bot.first-hour-gaps-bytes` there is no row count beside this id: a recording may not repeat a step, so the step list is the row bound. |
