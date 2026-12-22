# TB122

| # | Found | C# file (revision) | What goes wrong | Who depends on it | Ferroan does | Upstream |
| --- | --- | --- | --- | --- | --- | --- |
| TB122 | 25 Nov 2026, Q65c3a | `Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs`, ProcessEntityUpdates 5382–5423 (Pin8 `c401bceecd`, source inspection) | When the first full block in a callback reaches encoded position 900, the viewer is sent a reliable datagram with a zero count and no blocks before the datagram containing the part. The zero count ends the zero-coded body without a run length. `ObjectUpdateCompressed` does the same at position 1000 (`LLClientView.cs` 5476–5513). | No known viewer requires the empty datagram. | Send the part once if it fits one datagram. The compressed path splits at position 1000. Both the count gate and `emit`'s zero-count return suppress the empty datagram. D93 also preserves later updates when a part is too large (TB123). | Not filed yet |
