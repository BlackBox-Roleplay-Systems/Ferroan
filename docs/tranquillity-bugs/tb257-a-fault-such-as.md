# TB257

| # | Found | C# file (revision) | What goes wrong | Who depends on it | Ferroan does | Upstream |
| --- | --- | --- | --- | --- | --- | --- |
| TB257 | 8 Dec 2026, Q408 | Pin10 `7dbaf74dd6`, `Library/xmlrpc.dll` (`XmlRpcResponse.SetFault`, `XmlRpcResponseSerializer`) as `BaseHttpServer.HandleXmlRpcRequests` (1255–1286) uses it | A fault, such as the `-32603` written when a registered method throws, is serialized as an ordinary `<params><param>` struct of `faultCode` and `faultString`, not the `<fault>` element the XML-RPC specification requires. A client that follows the specification reads it as a successful reply. Seen in `fixtures/login/reply-fault.xml` from `cargo xtask login generate`. | No viewer depends on it; viewers report a failed login either way. | `ferroan-bot` treats a reply value that is exactly those two members as a fault, and still reads `<fault>`. Ferroan serves no XML-RPC faults of its own here. | Not reported yet |
