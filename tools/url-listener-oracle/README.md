# URL listener oracle

Records the pinned inbound script address listener over a real socket (Q925, row
P4.33e), the first half of the script address item's split. The pin's own
`BaseHttpServer` is bound twice on `IPAddress.Loopback` — once plain and once
over TLS — and handed to the pin's `UrlModule` through a subclass that opens its
two protected server fields (`UrlModule.cs` 91-92) before `SetupSceneModules`
runs `Initialise` and `AddRegion`, so the module registers its `/lslhttp/` and
`/lslhttps/` routes on the recorder's sockets and the simulator's own are never
bound. Two prims are rez'd beside them, each with the same fixed owner and its
own copy of one fixed LSL script — the same source twice, the second made for
the last two cases alone — and each script asks for its two plain addresses and
its secure one, so the recording is thirty-eight requests put on those sockets
by a raw `TcpClient` and the answers the listener read back off the wire —
status line, headers and body every one, plus what the script said.

```
cargo xtask url-listener generate
cargo xtask url-listener verify
```

The runner allocates both ports from the host's dynamic range and appends
`--port <n>` and `--secure-port <n>`; neither number reaches the fixture, which
carries a port token for each, so two runs on one machine — or two runs a month
apart — write the same bytes. The TLS listener needs a certificate and the pin
has no code that makes one, so the recorder makes its own: RSA 2048, SHA-256,
common name `localhost`, no subject alternative name, written to a PKCS#12 file
under the run's temporary directory and deleted with it (`Certificate.cs`).
Nothing in a run depends on a certificate left on the host by whoever ran it.

## What the document carries

`fixtures/url-listener/answers.txt` is one compact text file. Its header names
the pin, the runtime, the culture and the time zone the run was pinned to, the
loopback address it bound, the four placeholder rules and the one normalisation
they do not cover. Then one line naming four of the six addresses the two
scripts were granted, and thirty-eight cases of seven lines each: `case`, `port`
(`h` the plain socket, `s` the TLS one), `req` the request head, `body` the
payload after it, `ans` the answer's bytes, `end` how the answer's stream ended
(`eof` the peer closed it, `cap` the recorder gave up — its 20 s or 120 s
deadline, or the megabyte an answer may accumulate, `Recorder.AnswerBound` —
`reset` the peer broke the connection, `tls` the handshake failed) and `said`
what the script said, its lines joined with `" | "`. A `-` is nothing at all.

The cases, in the order the fixture holds them: a hit the script answers; the
four methods and one unusual one; the path and query as the script reads them; a
body carrying a byte order mark; nine content-type cases — eight
`llSetContentType`, one for each of the eight `CONTENT_TYPE_*` constants at
`SlConst.cs` 48-55, seven of which get the type the pin serves and HTML which
records `text/plain` because the pin's owner gate (`LSLSystemAPI.cs`
15381-15390) reads the owner viewer's own circuit address and no raw socket can
pass it, and a ninth through `osSetContentType`, which takes the MIME string
verbatim into `UrlModule.HttpContentType` (378-391) with no table behind it and
so reaches the binary arm the integer call cannot; a 301 and a 500 the script
sets; the URI at and one over the parser's bound; a body one over and one over
the parser's content length ceiling; a body at the ceiling, whose request is
closed after it is written and whose answer is therefore nothing; the script's own
time limit run out; two requests on one connection; a release, the answer to the
released address under GET and under the two methods the ordinary dispatcher
answers differently, and the answer to a code no script was ever granted; a hit
over TLS; plain HTTP on the TLS port and TLS on the plain port; a well-formed
plain request for the granted secure path and a well-formed TLS request for the
granted plain path; a body over the script VM's memory ceiling; the small request
that confirms the second script is live; and, last, the at-limit upload sent
complete.

A request the script answers gives the recording two lines and not one, and the
second is the reason the first is enough to tell two listeners apart. It reads
back the seven headers a listener has to expose. `HttpRequest.AddHeader`
(303-408) consumes `host`, `accept` and `content-length` into its own properties
and adds nothing to `m_headers`, so `llGetHTTPHeader` answers empty for all three
(`UrlModule.cs` 435-451 tries the lower-cased name and falls back to empty);
`user-agent` falls to the `default` arm, because its own case sits inside the
comment at 392-403; `remote_addr` and `remote_port` are added by
`HttpClientContext.OnRequestLine` (185-192) from the endpoint of the peer that
connected; and `x-ferroan-case` is a name no part of the pin knows. A listener
that exposed `Host` and `Accept` and lost the two endpoint fields would answer
the first line exactly as one that lost nothing does, which is why the second
line exists and why `Head` sends all four values explicitly: an absent header
answers the same empty string as a consumed one, and only a value on the wire
tells the two apart.

The order is not free. The release case releases one of the recorder's two plain
addresses and every case after it would answer 404 from the other, so it runs
after every case that uses one; and the last three cases run after every case
that needs the script to answer, two of them because each sends a body over the
script VM's memory ceiling, which stops the script it reaches.
`body-over-script-memory` is the first of the three and records what a live
script does with a body it cannot hold — `500` and the said line
`Script error: … Out of memory`, naming the **first** script's item. The other
two go to the **second** script, in the second prim, and between them they are
the reason that prim exists.
`at-limit-script-answer` sends one small `GET` to the second script first, and
the recorder refuses the recording when the script does not answer: a second
script that never compiled, was never rez'd, or was killed by the case above
reddens the run instead of quietly recording the ambiguity this pair exists to
remove. Its answer carries the second object's own key, name and position under
`X-SecondLife-*`, which is the fixture saying which of the two objects spoke and
not the run's logs saying it. `body-at-limit-upload` is last: all 78,905,344
bytes go out and the request completes, which is not a refusal — the 400 is
witnessed one byte over the bound — and its `said` is the out-of-memory stop
line for the second script, a line only a running script can produce. Sent to
the first, which the case above has already stopped, that upload would record the
same silence a listener that never posted the body at all records, and the
fixture could not tell the two apart; sent to one that is running, the silence
is a fact about the body and not about the listener. The address the
script releases is decided *inside* the script,
which compares the request's `x-script-url` with the addresses it was granted
and releases the other one, and the recorder refuses the recording if it ever
released the address the request arrived on — which would lose that request's
answer with it.

## Why the run is deterministic

Four things are not the same on the next run and the fixture may not carry them:
a UUID the pin made with `UUID.Random()` (every granted address and every
inbound request id), which becomes `<CODEn>` numbered by first appearance; the
`Date:` header of every answer, which becomes `<DATE>`; a port after
`localhost:`, which becomes `<PORT-H>` or `<PORT-S>`; and the port the pin
reports to the script as `remote_port`, which becomes `<CLIENT-PORT>`. That last
is the ephemeral port of the recorder's own socket — neither of the two it bound,
and different on every connection — and it is the one of the four *checked*
before it is replaced: `Recorder.CheckReportedPort` compares the digits the pin
wrote against `client.Client.LocalEndPoint` and fails the run when they are not
the same port, because a token standing for "the port this connection came in on"
is a claim, and a claim that hides a listener reporting the wrong endpoint is
worse than no claim at all. The check is the report against the socket and not
against a second reading of the pin. That is the whole rule, one pass over the
finished text in `Tokens.cs`, and nothing else is replaced — every other byte is
literal, which is what makes a one-byte change in an answer a failure rather than
a token.

The fifth is not a value and cannot become one. The pin writes its answer's
header block from a single `Hashtable` (`UrlModule.cs` 639) and enumerates it,
and .NET seeds `string.GetHashCode()` per process, so two runs of the same pin
on one host put the same eight `X-SecondLife-*` headers in two different orders.
`Recorder.OrderHeaders` sorts that group — `X-SecondLife-*`, `User-Agent` and
`Accept-CH` — ordinally among the positions it occupies, and leaves every other
header line where the pin wrote it.

The rest is held by the run: the time zone and the culture are set before the
first case, because the pin formats the region's position through
`string.Format` and its `Date:` through the current culture; the recorder's
`ClientHello` carries a fixed thirty-two byte random rather than a negotiated
one; and the four cases that wait out a deadline are the reason a generate takes
about three minutes — three on the pin's own 25 s script time limit, a literal at
`UrlModule.cs` 272, 340, 539, 574 and 617 with no configuration key behind it,
and `released-options` on the recorder's own 20 s read cap, because the answer
the pin gives an OPTIONS says `Connection: Keep-Alive` and no close follows it.
`verify` byte-compares the file, so a pin move,
a header the pin did not write before, or a change to the run's own environment
fails it; when the fixture names another revision it says so instead of
reporting a wall of differences that are all the pin. A failure it cannot excuse
prints the first line that differs with a window of both sides around the
character they part at, because the longest recorded answer is 625 characters and
a one-byte change is usually past any fixed cut from the start of the line: with
the cut at 400 the same run refused the recording and printed no difference at
all, the two lines it compared both being equal prefixes.

## Reference clone

The task clones the pin under the worktree's `.scratch` and does not use the
shared reference checkout directly; `FERROAN_REF` names the clone it prepares
from, which on this host is the full Pin10 checkout. The prepared clone carries
28,806 commits and a `.git/shallow` of 97 boundary entries, so the depth-1
Nerdbank.GitVersioning failure [docs/found/Q677.md](../../docs/found/Q677.md)
records does not reach this project — every build of it has passed, `.scratch/probe-build.log`, `.scratch/build*.log` and `.scratch/fix-build.log` each reading `0 Warning(s)` and `0 Error(s)`. That set is named as a glob and not counted: a count written here is stale by the next build, and this one was, the fourteenth arriving while the thirteenth was still being written down. It does not start the live harness.