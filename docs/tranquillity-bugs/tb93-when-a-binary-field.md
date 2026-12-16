# TB93

| # | Found | C# file (revision) | What goes wrong | Who depends on it | Ferroan does | Upstream |
| --- | --- | --- | --- | --- | --- | --- |
| TB93 | 25 Nov 2026, Q65b | `Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs`, `CreatePrimUpdateBlock`, and `LLUDPZeroEncoder.cs` lines 93–98 at `c401bceecd` (source inspection) | When a binary field exceeds its length prefix, C# writes the wrapped prefix followed by all the bytes. The viewer then misparses the rest of the packet. If the write could overrun the packet buffer, `EnsureRoom` throws instead. | Nobody identified | Refuse that full block with a diagnostic (D78). The 255-byte refusal is the full path only. The compressed path refuses a texture entry or texture animation past 65,535 bytes and still sends particles and extra parameters past the full-block prefix. `binary_fields_must_fit_the_wire_length` covers the difference. The ordinary live capture fits each prefix. | Not filed yet |
