# TB123

| # | Found | C# file (revision) | What goes wrong | Who depends on it | Ferroan does | Upstream |
| --- | --- | --- | --- | --- | --- | --- |
| TB123 | 25 Nov 2026, Q65c3a | Pin8 `c401bceecd`, `LLUDPZeroEncoder.EnsureRoom` (introduced in `a90bc6b805`), `LLClientView.ProcessEntityUpdates`, `LLUDPClient.FireQueueEmpty` 752–763, source inspection | When the encoded position plus the field length, half that length (rounded down) and four bytes exceeds 4096, the encoder throws even if the actual field would fit. The callback logs the exception. Remaining dequeued full parts, all queued terse blocks and the pending animation and material sends in that callback are lost. | No known viewer depends on this loss. | Send a part when its actual coded datagram fits. Drop only an oversized part, report `udp.datagram` and continue. The same drop applies to a compressed packet (D93, see also TB122). | Not filed yet |
