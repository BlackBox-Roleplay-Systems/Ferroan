# `live.port-base`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `live.port-base` | a 32-port block, a multiple of 32, outside the ephemeral range | `xtask/src/ports.rs` | hard | `FERROAN_LIVE_PORT_BASE` or `--port-base` picks the base | No C# counterpart. The harness refuses a base that is not a multiple of 32, so two bases never share a port, and a base whose block overlaps `/proc/sys/net/ipv4/ip_local_port_range` (32768–60999 by default), where any socket bound to port 0 can take one of its ports. The readout's configured value is the range's first port, the observed value the base. Where that file cannot be read, only the alignment is checked. Region slots (home, neighbour, standalone, console) are checked free for UDP as well as TCP. |
