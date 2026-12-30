# `bot.first-hour-gaps-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `bot.first-hour-gaps-bytes` | 16,384 bytes | `tools/bot/src/first_hour.rs` | hard | no | The pin has no counterpart: this bounds a file the test harness reads, `fixtures/first-hour/gaps.txt`, one line per step of the first hour and the item that closes it. The list holds one line per step and the step count is fixed by the scenario, so a file past the bound is not this list and the read stops before a line of it is parsed. The cap runs inside the read and not after it, so a file past the bound never reaches memory in full. There is no row count beside this id: an unknown step and a repeated step are both refused, so the step list is the row bound, and a count set above it could never fire while a count set below it would refuse a legitimate list the day the step list grew. |
