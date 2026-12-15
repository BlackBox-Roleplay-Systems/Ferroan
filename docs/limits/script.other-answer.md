# `script.other-answer`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `script.other-answer` | 32 events | `crates/ferroan-scripting/src/events.rs` | hard | no | Phlox `OTHER_ANSWER_LIMIT`, half `script.event-queue`. Another script's answer is dropped once the queue already holds this many events. The script's own events keep the whole depth. |
