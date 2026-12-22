# D79

| # | Decision | Chosen | Notes |
| --- | --- | --- | --- |
| D79 | Consume a one-time web login key before issuing its token | Pin8 can issue a token after a refused clear (TB94), and two callers that read the same key can both receive tokens. To enforce one use across service instances, Ferroan clears only the matching principal and key in one database update. A caller that loses the race gets the existing failed-authentication reply, just like a refused clear. There is no wire format change. The Pin8 fault fixture covers the refused write and the SQLite race test checks that only one token exists. Password resets write only the hash and salt on existing rows. They preserve a concurrent key clear and changes to `accountType` or `webLoginKey` made by `setauthinfo` (QR36, TB136). | Recorded by QR13 and QR36 |
