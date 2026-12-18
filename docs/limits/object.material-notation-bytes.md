# `object.material-notation-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `object.material-notation-bytes` | 4080 bytes | `crates/ferroan-client/src/material.rs` | hard | no | Pin8 logs `GenericStreamingMessage packet too large` and skips a notation whose UTF-8 form is longer than `UDPPacketBuffer.BUFFER_SIZE` minus 16. Ferroan measures that length before it builds the string and refuses. |
