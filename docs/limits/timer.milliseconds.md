# `timer.milliseconds`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `timer.milliseconds` | `i32::MAX` | `crates/ferroan-region/src/config.rs` | hard | no | [D19](../DECISIONS.md). C# accepts a timer that overflows signed milliseconds. |
