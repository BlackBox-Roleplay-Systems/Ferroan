# Inbound script address listener

`answers.txt` is one recording of the pinned inbound script address listener, taken over a real socket by [the URL listener oracle](../../tools/url-listener-oracle/README.md) at pin `7dbaf74dd6d4c520d31875b7e37a31fade29323a` (Pin10). The pin's own `BaseHttpServer` is bound twice on loopback, plain and over TLS, with the pin's `UrlModule` registered on both, and a rez'd LSL script answers whatever reaches it. Thirty-one requests go on those sockets from a raw `TcpClient` and every answer comes back whole: status line, headers and body, beside what the script said for each.

Twenty-seven comment lines open the file. They name what was recorded and how, give the two commands that regenerate and check it, and state the placeholder rule and the one normalisation. Then an `env` line — the pin, the runtime's major and minor, the culture, the time zone and the bound address, all of which a recording has to name because the pin formats the region's position through `string.Format` and its `Date:` header through the current culture — and a `setup codes` line naming the three addresses the script was granted, so a reader can tell which case arrived on which.

A case is seven lines, in this order:

| field | what it holds |
| --- | --- |
| `case` | the case's name |
| `port` | `h` the pin's plain HTTP socket, `s` its TLS socket |
| `req` | the request head as bytes went on the wire |
| `body` | the payload after the head, or `-` for none |
| `ans` | the answer's bytes, or `-` for none |
| `end` | how the answer's stream ended: `eof` the peer closed it, `cap` the recorder's read cap ran out, `reset` the peer broke the connection, `tls` the handshake failed |
| `said` | what the script said, its lines joined with `" | "` |

Every field is one line of escaped text, written by `tools/url-listener-oracle/Bytes.cs`: printable ASCII as itself, `\r`, `\n`, `\t` and `\\` by name, every other byte as `\x` and its two hex digits. A run of more than 32 identical bytes — the 65,536 the script VM's memory ceiling refuses, and the URI that runs to the parser's bound — is written as the byte's escape, the mark `×` and its count, so the fixture stays the size of the case and not of the run. The mark is U+00D7 and the encoder never produces it, so an encoding cannot be read two ways. A `-` means nothing at all, and `ans -` with `end eof` is an answer the pin does not give: the listener closed the connection before the script wrote anything.

Three kinds of value are not the same on the next run and become tokens by one written rule (`tools/url-listener-oracle/Tokens.cs`): a UUID the pin made with `UUID.Random()` becomes `<CODEn>`, numbered by first appearance in the file, so one value keeps one token everywhere and two never share one; the `Date:` header becomes `<DATE>`; and a port after `localhost:` becomes `<PORT-H>` or `<PORT-S>`. A fourth thing is not a value and cannot become one: the pin writes its answer's header block from a single `Hashtable`, and three consecutive processes enumerating the same eight names gave three different orders, so `Recorder.OrderHeaders` sorts the `X-SecondLife-*` group, `User-Agent` and `Accept-CH` ordinally among the positions they occupy and leaves every other header line where the pin wrote it. Everything else is literal, which is what `verify` tests: it byte-compares a fresh recording against this file, so a one-byte change in any answer reddens it.

The cases, in the order the file holds them — and the order is not free, because the release case removes one of the two plain addresses and the last case stops the script outright:

- `hit`, `method-post`, `method-put`, `method-delete`, `method-unusual`: a request the script answers under GET, and the same under POST, PUT, DELETE and `brew` — a method the pin's dispatch does not single out, and answers like any other.
- `path-and-query`, `body-with-bom`: what the script reads of the path, the query and a body carrying a byte order mark.
- `content-type-json` through `content-type-html`: the eight `llSetContentType` cases — the seven whose type the pin serves, and HTML, which records `text/plain`, because the pin's owner gate needs an owner whose viewer sent the request and a raw socket cannot be one.
- `status-301`, `status-500`: a status the script sets. The 301 carries `Content-Length: 0`, an empty `Location:` and no body, which is what the pin does with a redirect it did not write.
- `uri-at-bound`, `uri-one-over-bound`, `body-one-over-bound`, `body-over-content-length-ceiling`: the parser's bounds, each at and one over.
- `body-at-bound`: the body at the parser's ceiling, whose write side is closed after it is sent — the listener disconnects on a zero-length read, so the accepted side is witnessed by the absence of a 400 and not by an answer.
- `script-timeout`: the pin's own 25 s script time limit, run out, which answers `500` with no `X-SecondLife-*` headers at all.
- `two-requests-one-connection`: two request heads written onto one socket before either answer is read. The pin answers the first and closes — its own answer says `Connection: close` — so the second is never answered and `said` carries the first request alone. That is the recorded behaviour, not a gap in the recorder.
- `release`, `released`, `unknown-code`: a release, the answer to the address released, and the answer to a code no script was ever granted.
- `tls-hit`, `plain-on-tls-port`, `tls-on-plain-port`: the TLS listener answered, plain HTTP on the TLS port, and TLS on the plain port.
- `body-over-script-memory`: a body over the script VM's 131,072-byte ceiling, which stops the script. Last, because it stops the script.

Regenerate from a clean pin checkout:

```sh
cargo xtask url-listener generate
cargo xtask url-listener verify
```

The runner allocates both ports and appends `--port <n>` and `--secure-port <n>`; neither number reaches the file. The build uses `.scratch/oracle-sources` and `.scratch/url-listener-oracle/artifacts`. The reference checkout is not modified. A generate takes about two minutes, because two cases wait the pin's script time limit.

Nothing in `crates/` reads this file yet. Q925 is the recording and no code; P4.33a's inbound sections — grant, deny, hit, timeout and the post-removal 404 — are matched against it when that row's replay lands.