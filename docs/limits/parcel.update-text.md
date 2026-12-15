# `parcel.update-text`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `parcel.update-text` | 255 bytes per string, four strings | `crates/ferroan-client/src/circuit.rs` | hard | no | The template gives the packet's `Name`, `Desc`, `MusicURL` and `MediaURL` a one-byte length (`Variable 1`), so at most 255 bytes of each arrive and Pin10 stores them. Ferroan re-checks each field at 255 before the frame copies it into the parcel and refuses the whole update on the first field over the bound; a current-template packet cannot reach the refusal, so it stands guard over a template move that widens a field, keeping the four together inside the 8192 bytes `parcel.text` leaves over the empty element. |
