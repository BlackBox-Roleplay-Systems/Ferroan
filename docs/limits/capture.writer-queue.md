# `capture.writer-queue`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `capture.writer-queue` | 64 MiB of queued records | `crates/ferroan-capture/src/proxy.rs` | hard | no | No C# counterpart: the proxy is a Ferroan test tool. The writer thread appends records in order; a record that would take the queue past 64 MiB is refused and that exchange fails the proxy. Without the bound, 256 exchanges of up to 1 MiB each way could queue about 544 MiB on a stalled disk. The queue does not cap the capture file. |
