# `console.answer-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `console.answer-bytes` | 4096 bytes | `crates/ferroan-log/src/console.rs` | hard | no | No matching cap. `RemoteConsole.cs` bounds nothing: `HandleHttpSessionCommand` 552–557 puts `post["COMMAND"].ToString()` into `m_InputData` (116) whatever its length, and `ReadLine` 297 hands the whole of it to the question, so the text is kept and copied before anything could refuse it. The whole request body is bounded only by the web server's own limit. Ferroan counts the decoded answer's bytes before it copies it and refuses the post past 4096 with `413` and an empty `text/plain` body, leaving the question open so a later answer or the wait's bound still ends it. The readout's configured value is 4096 and the observed value is the byte count of the text that crossed it. Q804. |
