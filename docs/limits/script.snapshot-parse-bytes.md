# `script.snapshot-parse-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `script.snapshot-parse-bytes` | 67,108,864 bytes | `crates/ferroan-scripting/src/executor.cpp` | hard | no | The shim parses one blob into `ParsedValue` and `ParsedGlobal` values that cost about 80 and 112 bytes each, while a null list item is one blob byte, so a count bound of one byte per element would let a blob at `script.snapshot-bytes` drive several hundred megabytes of allocation on the script thread. The shim charges every list and entry count against a 64 MiB parse budget before it allocates, and refuses the charge that would cross it; the same budget bounds the table `push_parsed` builds for a list. The readout's observed value is the charge the parse would have taken. An ordinary snapshot is far under it: the fixture's globals parse to a few kilobytes. |
