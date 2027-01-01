# URL listener oracle

Records the pinned inbound script address listener over a real socket (Q925, row
P4.33e), the first half of the script address item's split. The pin's own
`BaseHttpServer` is bound twice on `IPAddress.Loopback` — once plain and once
over TLS — and handed to the pin's `UrlModule` through a subclass that opens its
two protected server fields (`UrlModule.cs` 91-92) before `SetupSceneModules`
runs `Initialise` and `AddRegion`, so the module registers its `/lslhttp/` and
`/lslhttps/` routes on the recorder's sockets and the simulator's own are never
bound. A prim with a fixed owner and a fixed LSL script is rez'd beside them,
the script asks for its two plain addresses and its secure one, and the
recording is thirty-one requests put on those sockets by a raw `TcpClient` and
the answers the listener read back off the wire — status line, headers and body
every one, plus what the script said.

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
loopback address it bound, the three placeholder rules and the one normalisation
they do not cover. Then one line naming the three addresses the script was
granted, and thirty-one cases of seven lines each: `case`, `port` (`h` the plain
socket, `s` the TLS one), `req` the request head, `body` the payload after it,
`ans` the answer's bytes, `end` how the answer's stream ended (`eof` the peer
closed it, `cap` the recorder gave up — its 20 s or 120 s deadline, or the
megabyte an answer may accumulate, `Recorder.AnswerBound` — `reset` the peer broke
the connection, `tls` the handshake failed) and `said` what the script said, its
lines joined with `" | "`. A `-` is nothing at all.

The cases, in the order the fixture holds them: a hit the script answers; the
four methods and one unusual one; the path and query as the script reads them; a
body carrying a byte order mark; the eight `llSetContentType` cases, one for each
of the eight `CONTENT_TYPE_*` constants at `SlConst.cs` 48-55 — seven of them get
the type the pin serves and HTML records `text/plain`, because the pin's owner
gate (`LSLSystemAPI.cs` 15381-15390) reads the owner viewer's own circuit address
and no raw socket can pass it; a 301 and a 500 the script sets; the URI at and one
over the parser's bound; a body one over and one over the parser's content
length ceiling; a body at the ceiling, whose request is closed after it is
written and whose answer is therefore nothing; the script's own time limit run
out; two requests on one connection; a release, the answer to the released
address, and the answer to a code no script was ever granted; a hit over TLS;
plain HTTP on the TLS port and TLS on the plain port; and, last, a body over the
script VM's memory ceiling.

The order is not free. The release case releases one of the recorder's two plain
addresses and every case after it would answer 404 from the other, so it runs
after every case that uses one; and the last case stops the script outright, so
it runs last. The address the script releases is decided *inside* the script,
which compares the request's `x-script-url` with the addresses it was granted
and releases the other one, and the recorder refuses the recording if it ever
released the address the request arrived on — which would lose that request's
answer with it.

## Why the run is deterministic

Three things are not the same on the next run and the fixture may not carry
them: a UUID the pin made with `UUID.Random()` (every granted address and every
inbound request id), which becomes `<CODEn>` numbered by first appearance; the
`Date:` header of every answer, which becomes `<DATE>`; and a port after
`localhost:`, which becomes `<PORT-H>` or `<PORT-S>`. That is the whole rule,
one pass over the finished text in `Tokens.cs`, and nothing else is replaced —
every other byte is literal, which is what makes a one-byte change in an answer
a failure rather than a token.

The fourth is not a value and cannot become one. The pin writes its answer's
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
one; and the two cases that wait on the pin's script time limit are the reason a
generate takes about two minutes. `verify` byte-compares the file, so a pin move,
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