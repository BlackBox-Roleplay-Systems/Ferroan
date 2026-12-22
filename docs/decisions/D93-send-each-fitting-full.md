# D93

| # | Decision | Chosen | Notes |
| --- | --- | --- | --- |
| D93 | Send each fitting full prim update and preserve later updates | Suppress the empty datagram before a first part at the 900-byte full split and at the 1000-byte compressed split (TB122). If a part's finished zero-coded datagram exceeds 4096 bytes, on either path, report and drop that part, then continue with the callback's remaining updates (TB123). | Viewers need the complete part. libopenmetaverse cannot decode TB122's trailing zero count as a complete run. No viewer depends on the empty packet or on losing unrelated updates. Approved by the manager. Recorded by Q65c3a. |
