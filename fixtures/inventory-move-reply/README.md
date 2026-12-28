# Inventory move replies

`<case>.json` is the output of [the HTTP oracle's move-reply commands](../../tools/http-oracle/README.md) at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`, one file per case, and `manifest.txt` carries the format, the revision, one line naming what was run and the six case names in the oracle's emission order. `cargo xtask http move-reply-verify` recomputes every file from the pin and compares each one byte for byte. Every case runs twice and the two runs must produce the same JSON, so a case that depends on port order or on the responder's timing does not record.

Each case runs the unmodified pinned `XInventoryServicesConnector` (`Source/OpenSim.Services.Connectors/Inventory/XInventoryServicesConnector.cs`) against a loopback responder that injects one reply at status 200 and captures the request. The connector reads every reply through `ServerUtils.ParseXmlResponse(Stream)` (841) and rethrows what that raises (847), so what a file records is what `Scene.MoveInventoryItem` (`Scene.Inventory.cs` 1685–1700, which has no `try`) sees when the inventory service answers a document the reader cannot parse. These are fault and shape tests over an injected reply and not production traffic.

Each file has four objects:

- the call — `call` (`move` for `MoveItems` 487–514, `get` for `GetItem` 536–561), `principal`, `item` and `folder`, the arguments the case gave the connector. Every case names its own `item`, because the connector's item cache is static and outlives the call: a case that reused an id another case had cached would answer from the cache and post nothing.
- `injected_response` — `status`, `content_type` and the `body` the responder wrote back.
- `request` — what the responder captured: `method`, `path`, the urlencoded `body` and its `body_bytes`. This is the other end of the same post, so a Rust test can require the port to post what the connector posted and not merely to post something.
- `outcome` — `returned` (`true`, `false` or `null`) and `threw`. A method that threw carries `exception` and no `returned`, because there was no return.

## The six cases

The four `MoveItems` cases are the roads a move's answer can take, and the finding Q854's review raised is that Ferroan took two of them for one.

- `move-truncated` — `<ServerResponse><RESULT>`, the 24 bytes the review posted at a healthy move: a `ServerResponse` whose `RESULT` is opened and never closed. `ReadElementContentAsString` (`ServerUtils.cs` 477) meets the end of the stream where `</RESULT>` should be and throws; the stream overload (537–545) has no `catch`, so it leaves `MoveItems`, which catches nothing, and the connector rethrows at 847. Recorded: `threw: true`, `exception: XmlException`.
- `move-refused` — `<ServerResponse><RESULT>False</RESULT></ServerResponse>`, a valid refusal. `CheckReturn` (131–146) reads it as false and `MoveItems` returns false without throwing. This is the road the read-backs still run down, and the one a decoder that raised on every unusable answer would break.
- `move-accepted` — the same envelope over `True`. Returns true without throwing.
- `move-no-server-response` — `<other>a</other>`. `ReadToFollowing` (541) finds no root and 543 answers an empty dictionary, which `CheckReturn` reads as false: a refusal and not a failure. It is the case that tells the two apart, because the string overload's swallow (525) also answers an empty map for a document that never parsed.

The two `GetItem` cases are the other half, and they are why the strict decode is the move's alone.

- `getitem-truncated` — the same 24 bytes. `GetItem` wraps its request in a `catch` (550–555) that answers null, so the exception that left `MoveItems` is caught here and the caller sees no row. Recorded: `returned: null`, `threw: false`.
- `getitem-refused` — the valid `False`. Null, for the same reason: `CheckReturn`'s false at 545.

## What the recording does not witness

`MoveItems`' answer is a `bool` and nothing else: the pin discards it apart from the warning at 1692, so a file records the value and not which line the connector took to reach it. The rows behind a successful read-back are `fixtures/give`'s, and this suite carries none — a `GetItem` that answered a row is not one of these cases, and the Rust test says so rather than comparing a shape it does not hold.

The scan's other divergence is unchanged and recorded elsewhere: `ReadToFollowing` finds a `ServerResponse` at any depth, while Ferroan's scan looks for the root at the top level and after each element it skips, so one nested inside another element is missed. `BuildXmlResponse` always emits the root, so no connector nests it; [crates/ferroan-http/README.md](../../crates/ferroan-http/README.md) and [docs/found/Q583.md](../../docs/found/Q583.md) carry it.

## What compares against it

`the_client_answers_what_the_pinned_connector_answered` in `crates/ferroan-region/src/inventory_ops_drive.rs` walks the manifest and requires Ferroan's `InventoryClient` to answer what the connector answered for every injected body — an `Err` where the pin threw, the same `bool` where it returned one, `Ok(None)` where it answered null — and to post the body the pin posted. `a_malformed_move_reply_ends_the_job_before_any_read_back` in the same module drives the worker over `move-truncated`' bytes and requires the job to end at 1691 with nothing read back and nothing sent, and requires those bytes to be the ones this suite injected. `every_http_fixture_matches_serverutils` in `crates/ferroan-http/tests/oracle_fixtures.rs` compares both `ServerUtils` overloads over the seventeen `xml-stream-*` inputs in [fixtures/http](../http) side by side, which is where the difference between them is measured rather than described.