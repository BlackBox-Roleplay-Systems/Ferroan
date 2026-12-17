# TB252

| # | Found | C# file (revision) | What goes wrong | Who depends on it | Ferroan does | Upstream |
| --- | --- | --- | --- | --- | --- | --- |
| TB252 | 7 Dec 2026, Q406 | Pin9 `41f18f983b` (unchanged at Pin10 `7dbaf74dd6`), `LLUDPServer.cs` `SendPacketFinal` (1101–1116) | The ack loop runs `while (dataLength + 5 < MTU && ackCount < 256 && ...)`, so on a plain reliable packet of at most 370 bytes it can append a 256th ack, and `(byte)ackCount` then writes the count byte as 0 with `MSG_APPENDED_ACKS` set. A reader takes a count of 0 as no acks, so all 256 are lost (the sender resends those packets) and the 1024 ack bytes are left at the end of the body. Needs 256 or more pending acks at one send. Seen by reading the pinned source while rewriting the framer; not exercised by an oracle or capture. | No known viewer or server depends on it. | Ferroan stops at 255 acks (`MAX_APPENDED_ACKS`), so the count byte always matches the acks written. | Not filed. |
