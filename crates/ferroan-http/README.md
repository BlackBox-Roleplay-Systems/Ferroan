# ferroan-http

Robust form bodies, `<ServerResponse>` documents and LLSD over HTTP.

`src/query.rs` and `src/xml.rs` follow Tranquillity `Source/OpenSim.Server.Base/ServerUtils.cs` at `713857f10b8e91a639a967d4354a4682b080793c`:

- `ParseQueryString` and `BuildQueryString`
- `BuildXmlResponse` and `ParseXmlResponse`

The comparisons are `fixtures/http`, written by `cargo xtask http` calling that C#. `ServerUtils.cs` is not copied. Percent-encoding is what `HttpUtility.UrlEncode` / `UrlDecode` do when those methods call them: UTF-8, space as `+`, lowercase hex, and the safe set `!()*-.0-9A-Z_a-z`. Nested maps in a query string are compact JSON, which is what LitJson writes.

## Overview

Robust form bodies, `<ServerResponse>` XML and LLSD over HTTP, on axum and reqwest. A form call follows `MakeRequest` (non-2xx is an error) or `MakePostRequest` (the body is parsed either way). `accepted_nodelay` sets `TCP_NODELAY` on every accepted socket, matching `HttpListener.cs`. reqwest keeps its default `tcp_nodelay(true)`, matching `OutboundUrlFilter`.

## Control-plane access

`control_plane::ControlPlaneAccess` ports `Source/OpenSim.Server.Handlers/Base/ControlPlaneAccess.cs` (the general `Authorize` address policy; header and revision in the file). It moved here from `ferroan-region` (Q433) so the region, `ferroan-services` and `ferroan-robust` share one implementation. `from_config` reads both `ControlPlaneTrustedHosts` and `TrustedControlPlaneHosts` from `[Security]` and `[Network]`, plus `[Network] hostname`; `resolve` resolves names before listening; `allows` trusts loopback and the listed addresses and refreshes names on an untrusted call at most once a minute. `normalize_address` maps IPv4-mapped IPv6 to IPv4. The policy details are in the [region guide](../ferroan-region/README.md). The tests compare against `fixtures/pin3/trust.json`, which calls the C# class through the [Pin3 oracle](../../tools/pin3-oracle/README.md). Its bounds are `control.hosts`, `control.host-bytes` and `control.addresses` in [LIMITS.md](../../docs/LIMITS.md); over one, `from_config` or `resolve` returns `ControlPlaneError::Limit`.

## Listening

`src/serve.rs` is the listener a Ferroan HTTP server serves through, and it carries the two families of bound the pin puts on an accepted connection and `axum::serve` does not.

The four silence budgets are the pin's, at the figures `HttpClientContext.cs` 42-46 declares and nothing in the tree overrides from configuration. A connection walks four phases, and each phase's budget is a *silence* budget measured from a mark and not from every byte read. The pin stamps `LastActivityTimeMS` at the accept (`ContextTimeoutManager.cs` 322), at the request line and at request completion (`HttpClientContext.cs` 197, 453) and on the send path (500, 518, 531, 558, 589, 654), and leaves it alone for a header block or a body (161-183); this build stamps the header block's blank line in place of request completion, so the two clocks start apart on a request that carries a body, which is the divergence recorded below. A connection walks the first three in order and then returns: once a response has gone out, its next request line puts it back under `TimeoutMaxIdle`, because `OnRequestLine` clears the keep-alive monitor (195-197) and `FirstRequestLineReceived` and `FullRequestReceived` stay set until `Cleanup` (247-248).

| phase | entered when | limit id | pin |
| --- | --- | --- | --- |
| nothing read | the socket was accepted | `http.header-timeout` | `TimeoutFirstLine`, 10 s |
| request line ended | a complete request line | `http.request-timeout` | `TimeoutRequestReceived`, 30 s |
| header block ended | its blank line, or a served connection's next request line | `http.max-idle` | `TimeoutMaxIdle`, 180 s |
| response written | the first byte went out | `http.idle-timeout` | the 60 s `m_keepAlive` default `HttpResponse.Send` writes over `TimeoutKeepAlive` with |

A connection that runs past its budget is closed with no status line, which is what the pin does: `ProcessContextTimeouts` ends it through `Disconnect`, and `Disconnect` flushes only on `SocketError.Success` (`HttpClientContext.cs` 309-340). The pin measures from one process-wide thread that scans at most once a second; this measures from the connection's own last activity on the connection's own task, so the close lands at the budget rather than at the next scan and no watcher is spent per connection. A handler that runs past its budget loses its connection the same way, because hyper makes the connection's next read while the handler is still running, so its response is never written; a client that has gone is not waited for, and running a state-changing request to its end anyway is the point this item's split leaves open. One divergence is recorded in the module: the pin's whole-request budget covers a body as well as its headers, so a client that sends headers and then stalls its body is under `http.request-timeout` there and under `http.max-idle` here.

The two caps are Ferroan's, because the pin has none: `HttpListener.cs` 123-209 accepts with no counter and `HttpContextFactory.m_activeContexts`'s `Count` is never read. `http.connections` is the process total across every listener and `http.connections-per-peer` is one address's share of it, keyed on the address and not on the endpoint, so the many connections a region or a proxy holds from one address are what gets counted. A connection over a cap is accepted and then closed without a byte — the answer a full backlog gives — and the listener keeps accepting.

`served` returns the listener `axum::serve` takes. It sets `TCP_NODELAY` on every socket it accepts, as `accepted_nodelay` does for a listener that is not wrapped, and taps the result because axum's `Connected` impl for a connection address is written for `TapIo` and not for a bare custom listener.

## Limits

| Limit | Value | Tranquillity |
| --- | --- | --- |
| XML characters | 50_000_000 | `XmlReaderSettings.MaxCharactersInDocument` |
| XML depth | 64 | none; the reader recurses and the root scan would too |
| Query bytes | 1 MiB | none |
| Fields in one map | 4096 | none |
| Built query | 2 MiB (`http.built-bytes`) | none; `BuildQueryString` appends without a cap |
| HTTP body | 50_000_000 bytes | the server's own buffering |
| First-line silence | 10 s (`http.header-timeout`) | `TimeoutFirstLine` |
| Request silence | 30 s (`http.request-timeout`) | `TimeoutRequestReceived` |
| Idle before a response | 180 s (`http.max-idle`) | `TimeoutMaxIdle` |
| Idle keep-alive | 60 s (`http.idle-timeout`) | `m_keepAlive` as `HttpResponse.Send` writes it |
| Open connections | 16,384 (`http.connections`) | none |
| Open connections per address | 1,024 (`http.connections-per-peer`) | none |

The connection limits answer with no response at all. A connection that runs past one of its silence budgets is closed with no status line, because the pin ends a timed-out context through `Disconnect` and `Disconnect` flushes only on a clean socket; a connection that arrives over either cap is already accepted by the time the budget refuses it, so it is closed without a byte, which is the answer a full backlog gives, and the listener goes on accepting. Each leaves a readout under the id its row names, carrying the configured bound, what was observed and the route and peer address.

Over a limit on a document, a query or a body, Ferroan returns `HttpError::Limit`. Tranquillity's XML parser returns an empty dictionary when the reader throws, including when the character cap is hit. A malformed document still becomes an empty map here, matching that swallow. Depth is the extra refusal, in both places that walk nesting — the reader's `type="List"` children and the scan that looks for the `ServerResponse` root: a 64-deep reply is not a document a connector sends, and following the nesting without a bound uses the stack without one.

Two rules of the pin's are enforced where the Rust side used to be looser, and `fixtures/http` now records each. A character written in a form body is already a complete one, so a surrogate pair is assembled only from `%uXXXX` and a character above U+FFFF is kept rather than narrowed to 16 bits. And the XML 1.0 `Char` production rejects a control character in text, in CDATA and in an attribute value, which makes the whole document unreadable and the answer an empty map; a numeric reference was already refused, and the characters written in the document now are too.

One difference is kept. The scan looks for the root at the top level and after each element it skips, so a `ServerResponse` nested inside another element is not found and the document answers an empty map, where the pin's `ReadToFollowing` finds it at any depth. No connector nests it — `BuildXmlResponse` always emits the root — and the measured pin answers are in [docs/found/Q583.md](../../docs/found/Q583.md).

`crates/ferroan-http/tests/robust_forms_fuzz.rs` is the deterministic bounded campaign behind those two and behind the depth bound: six fixed seeds, a fixed iteration count per family, generated from splitmix64, no socket, about eight seconds in debug. It drives the form entry points, both builders, the reply parser and `FormBody`/`read_body`, and accepts a result only as `Ok` or as the structured refusal documented here. No generated input reaches `http.built-bytes` — the maps it builds are a few kilobytes, and every production caller of the builder hands it scalars it built itself — so tests drive the cap directly and assert the refusal, the length it reports and the boundary on all three arms — a list term, a scalar value and a nested map are each charged their exact encoded length before `url_encode` or `write_json_map` allocates it. Two readouts are measured outside that file, in `tests/xml_depth_readout.rs` and `tests/built_query_readout.rs`, because `ferroan_diag`'s counters are process global and cargo runs one binary's tests in parallel threads: a delta counted where another test can raise the same id counts that test's hit too. The findings, the measured pin answers and the mutation proofs are in [docs/found/Q583.md](../../docs/found/Q583.md).

`BuildQueryString` throws on a null value (`NullReferenceException`). `BuildXmlResponse` skips nulls and throws `ArgumentException` on an empty element name. Both are errors here.

## LLSD

Request bodies are classified the way `OSDParser.Deserialize(Stream)` classifies them, case-sensitive prefixes from libopenmetaverse `a3596616`: `<llsd>`, `<?xml`, `<? llsd/xml`, `<? llsd/notatio`, `<? llsd/binary`. The binary serializer writes `<?llsd/binary?>` with no space, which that stream check misses and then tries as JSON. Ferroan accepts both headers and decodes them with `ferroan-llsd`.

A body that matches none of those is JSON in Tranquillity. `ferroan-llsd` has no JSON codec, so the call returns `HttpError::Unsupported`. Response selection follows `BaseHttpServer.BuildLLSDResponse` for XML types and refuses `application/llsd+json` and `application/json` for the same reason. The fallback, and the usual Robust reply, is informal LLSD XML (`to_xml`).

## XML-RPC

`src/xmlrpc.rs` is Robust's XML-RPC surface in both directions: on the server side `parse_call` reads a `methodCall` and `serialize_reply` writes a `methodResponse`, written from the XML-RPC specification and `BaseHttpServer`'s dispatch at the pin, and checked against the `xmlrpc.dll` recordings in [fixtures/login](../../fixtures/login/README.md), written by `cargo xtask login generate`. A fault is a plain two-member parameter struct (`faultCode`, `faultString`), not a `<fault>` element — what `xmlrpc.dll` writes (TB257) — and struct members are written in ordinal key order: a live `Hashtable` of strings enumerates in a per-process order because .NET randomizes string hashes, so the oracle folds member order and the fold against a live server's own byte order is P1.13g's.

The client half is `serialize_call` and `parse_response`, which the gatekeeper connector in `ferroan-services` builds a `link_region` request with and reads the reply back (Q37a2a). Both directions are checked against the pin's own bytes in [fixtures/hg-baseline](../../fixtures/hg-baseline/README.md), recorded by `cargo xtask live hg-pair` from two grids of the harness that link to each other: the pin's request serializer spells an empty string as the open-and-closed pair `<string></string>` while its response serializer self-closes it as `<string />`, and a `Writer` threads that difference through the value writer so neither direction has to guess which of the two it is writing. `parse_response` answers the fault the pin's `IsFault` rule names — a struct of exactly two members, `faultCode` an integer and `faultString` a string, is a fault and not a parameter.

The deserializer's CLR mapping is the part the login handlers null-check against, and the recordings settle it: a `<string>` of the ASCII whites — space, tab, line feed, carriage return — and a bare empty `<value>` are the CLR `null`, while `<string> a </string>` keeps its text and spaces; VT, FF, NEL, the no-break space, U+1680, U+2000, U+2028/9, U+202F, U+205F and U+3000 each read as String, recorded row for row in `request-strings.json`; `dateTime.iso8601` carries only the compact `yyyyMMddTHH:mm:ss` form the assembly's own format string accepts, and a dashed date throws inside `Deserialize`, which `BaseHttpServer` answers the 404 a decode failure answers. A `Date`'s `ToString()` is the en-US text `request-types.json` records for `20261210T09:05:07`: `12/10/2026 9:05:07`, then U+202F — the narrow no-break space .NET 10 writes for `tt` — then `AM`. The bot's client half is `tools/bot/src/xmlrpc.rs`, whose tests parse the same recorded calls and replies. The `<i4>` and `<int>` text runs through the `Int32.Parse` grammar the deserializer feeds those two to, and the `<boolean>` through that same grammar at the narrower Int16 range `request-integers.json`'s overflow rows name — 0 and 1 are the Booleans, any other integer lands as its own text, word-bools are decode failures, and the parser's own white set and NUL-tail rule apply through the character references the wire can carry — while `<double>` trims with the parsers' own white and NUL tail and differs from the pinned grammar only on the comma-grouped thousands, recorded row for row in `request-doubles.json`. The reader keeps a string member's carriage returns as written — no end-of-line normalisation — and a character reference arrives as the character it names, recorded byte for byte in `request-strings.json`. The writer's escapes, recorded by `fault-set-login-level-escapes.xml` and `fault-set-login-level-escapes-controls.xml`, are the three entities, the controls XML 1.0 forbids in content as uppercase hex references, and everything else raw, the carriage return included. The writer spells a `Real` as the pinned `.NET 10` text does — shortest round-trip digits, the fixed form while the exponent runs from -4 to 16 and the `E+NN`/`E-NN` form past it, the specials and the signed zeros as words — recorded over forty-one values in `reply-doubles.xml`.

The three integer and boolean decode arms' grammar is recorded the same way, and it settled a range: `request-integers.json` drives forty-five texts under each of `<i4>`, `<int>` and `<boolean>` — 135 cases, each carrying the CLR type and the `.ToString()` value the pinned parse produced or the exception it threw — and its overflow rows name the type each arm parses with, an Int16 for `<boolean>` against an Int32 for the two integer arms. `the_integer_and_boolean_grammar_matches_the_recording` replays every row from `crates/ferroan-services/tests/login_wire.rs`; the unit matrices beside the source carry the rows the recording does not.

## HTTP

`form_router` is an axum `POST` that reads a form body and writes `text/xml`. `post_form` and `post_llsd_xml` are the reqwest client. Ordinary CI compares the committed oracle fixtures in Rust tests; the [Linux live workflow](../../.github/workflows/live.yml) runs `cargo xtask http verify` and `cargo xtask http status-verify` against C# and exercises these helpers through the asset and region-login checks. Viewer-gate evidence belongs in [TASKS.md](../../TASKS.md).

`post_form` follows `SynchronousRestFormsRequester.MakePostRequest` at Tranquillity `858321883f5487a5d192d36ea9d7b90fa468310c`: the XML body is parsed whatever the HTTP status is. Callers that follow `MakeRequest` pass `FormOptions::checked`. A checked call returns `HttpError::Status` with the numeric code and does not read the body. The error text excludes the URL and the body. `WebUtil.cs` is not copied. The 36 cases under [fixtures/http-status](../../fixtures/http-status/README.md) record both policies. `post_form_with_client_text` answers the reply text before the parse, which is what `SynchronousRestFormsRequester.MakeRequest` returns at `7dbaf74dd6d4c520d31875b7e37a31fade29323a` (`WebUtil.cs` 1227-1313): a 200 whose `ContentLength` is absent or zero leaves it empty (1280-1286, 1312), and a caller that follows the pin's groups connector checks that length before parsing (`GroupsServiceRemoteConnector.cs` 720-721). `post_form_text` is that call on the shared client, for the connectors that read the body before deciding to parse it: `PresenceServicesConnector.GetAgents` checks the same length at `7dbaf74dd6d4c520d31875b7e37a31fade29323a` (`PresenceServicesConnector.cs` 322-326), where an empty reply is its `null` and never reaches `ParseXmlResponse`.
