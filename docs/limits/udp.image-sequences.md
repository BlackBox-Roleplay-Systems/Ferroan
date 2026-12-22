# `udp.image-sequences`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `udp.image-sequences` | 100,000 local ids per circuit | `crates/ferroan-client/src/circuit.rs` | hard | no | Pin9 `HandleObjectImage` keeps one sequence per `ObjectLocalID` and clears the map only after 30 seconds with no image packet (`LLClientView.cs` 9858–9886). That map is unbounded. Ferroan refuses a new local id once the map holds `region.objects` entries. An id already stored still accepts a newer sequence. The 30-second clear still drops the map. |
