# `otlp.lookups`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `otlp.lookups` | 1 | `crates/ferroan-log/src/otlp.rs` | hard | no | There is no OTLP export in C#. [D6](../DECISIONS.md) keeps blocking work off the caller and off a thread per call. One shared resolver thread runs one lookup at a time. A second lookup while that slot is held is refused at once. |
