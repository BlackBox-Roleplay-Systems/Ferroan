# ferroan-outbound

The outbound URL filter P4.32 ports: the host lists a `[Network]` key carries, the address test over them, and the `Uri` authority that test judges.

## Overview

`Source/OpenSim.Framework/OutboundUrlFilter.cs` at the pin in [docs/REFERENCES.md](../../docs/REFERENCES.md) decides whether a script may reach a URL. Two Ferroan callers ask it: `llHTTPRequest` and the XML-RPC remote-data gate, both in `ferroan-region`, and the dynamic texture's `Image` command in `ferroan-modules`. Q602 (P5.61) moved the filter here so the second caller does not have to depend on the region binary.

The crate is a leaf. It depends on `ferroan-diag` and nothing else in the workspace, it has no `cfg(target_os)` restriction, and it opens no socket: name lookup is injected as a `Dns`, which carries a resolver the caller supplies when it has one (Q843), and the IPv4 range test follows `OutboundUrlFilter` and `LukeSkywalker.IPNetwork` on the fixture strings.

## What is here

- `Dns`, `Resolver`, `IpAnswer`, `parse_ip_answer`, `parse_v4`, `format_v4` and `cidr_contains`. The IPv4 parser is .NET's `IPv4AddressHelper.Common.cs` `ParseNonCanonical`, restated because this crate does not depend on the one that records it. `lookup` answers a literal from its own text, then the injected table, then — when the table does not carry the name and `with_resolver` attached one — that resolver, which is how Q843 gives a shipped region the host's resolver the way the pin's filter reaches `Dns.GetHostAddressesAsync` directly. `with_resolver` takes the map by value and keeps it, so attaching a resolver does not throw away a harness's table. An empty answer is `Err(())`: .NET throws rather than returning nothing, and the two readings differ below the filter, because `CheckAllowed`'s catch allows a failed lookup while `ConnectToAllowedAddress` has no address to allow. A `Dns` built without a resolver is the table alone, which is every caller before Q843.
- A resolver is a blocking call, so which lookup carries one is a threading decision this crate states and does not make. The region's frame loop answers the script thread's scene calls and the filter's pre-check runs there, so Q843 attaches the resolver to the lookup its HTTP wire runs on its own worker and gives the doors the table alone. The lock counts as much as the call: the wire's `connect` judges under the module lock the frame loop's pre-check waits on, so the region resolves the request's own host before taking it and hands `connect` a `Dns` answering that one name from the answers already taken. `crates/ferroan-region/entries/script-outbound-doors.md` carries that row's reasoning, the one request shape it costs, and the witnesses that hold both halves.
- `Filter` and `allowed_answers`. The blacklist and the exception lists, the host exceptions and their refresh interval, and the per-address test `CheckAllowed` makes.
- `allowed_http` and `allowed_absolute`. The URL-level entry points over that filter, and the one implementation of the parse, the lookup and the port test both callers ask. `allowed_http` is the request module's URL: `parse_http_url` first, which answers only `http` and `https`, then the host lookup and the port. `allowed_absolute` takes what `Uri.TryCreate(url, UriKind.Absolute)` hands the filter, which is the form the `SendRemoteData` gate and the dynamic texture's `Image` command use, and it judges `url.Host` and `url.Port` whatever the scheme is. Each answers `Option<bool>`, where `None` is text that is not a URL at all and the caller refuses before it reaches the filter.
- `parse_http_url` and `parse_absolute_url`. The `Uri` authority: the scheme test, userinfo, the bracketed IPv6 literal, the default port and the canonical host.
- `explain_list`, which formats a parsed list the way the fixture line does.
- `Bound`, `ROUTE` and the three caps the filter enforces: `VALUE_BYTE_CAP`, `FILTER_ENTRY_CAP` and `HOST_BYTE_CAP`.

The refusals report under the `script-http` route, so the limit ids stay the ones [docs/LIMITS.md](../../docs/LIMITS.md) records for P4.32 and the document does not move under them.

## Status

Done: the filter, moved out of `crates/ferroan-region/src/script_http.rs`, which depends on this crate and re-exports it, so the request module's behaviour and its tests are unchanged. The redirect and proxy helpers stayed with the request module, because they are about a request's `Location` rather than about the filter. The request module's `ScriptHttp::check_allowed` and `ScriptHttp::check_allowed_absolute` were rewritten to call `allowed_http` and `allowed_absolute` rather than carry their own copies of the parse, the lookup and the port test, and `ferroan-modules`' `Image` gate calls `allowed_absolute` as the pin's handler does.