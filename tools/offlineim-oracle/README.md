# Offline IM oracle

Runs the pin's `OfflineIMServiceRobustConnector` on a loopback `BaseHttpServer`
and records every reply as its raw bytes, and calls the pin's three
`IOfflineIMData` plugins so Rust and C# can write to each other's rows.

```sh
cargo xtask offlineim service-generate   # writes fixtures/offlineim/service.json
cargo xtask offlineim service-verify     # checks the bytes against a new run
cargo xtask offlineim cross              # Rust and C# write to each other's rows
```

The service run takes the pin, the action, a port and the fixture path, and its
SQLite file is temporary. It records SQLite only. The HTTP forms and the stored
XML are the same connector, service and serializer on every backend, and what
differs is the store, which `cross` compares instead;
[the fixture README](../../fixtures/offlineim/README.md) says the same.

`cross` alternates writes between the two implementations on all three backends
and compares the rows each side reads after every write. That is what measures
TB335 — PostgreSQL replaces a second message from one sender to one recipient and
SQLite and MySQL add one — rather than asserting a row count from either
implementation alone. It calls the `deleteold` mode per backend as well, so the
two-week expiry runs against live MySQL and PostgreSQL rows on the pinned
connector and on the port, and not on SQLite alone. It needs `FERROAN_OFFLINEIM_ORACLE`,
`FERROAN_OFFLINEIM_CROSS=1`, `FERROAN_MYSQL_URL` and `FERROAN_POSTGRES_URL`, and
takes `FERROAN_OFFLINEIM_ADO_MYSQL` and `FERROAN_OFFLINEIM_ADO_POSTGRES` for the
two SQL legs; the SQLite leg runs on the oracle alone. Those strings are not
printed; a connection error is truncated at `password=`. The two SQL legs point
at the containers `cargo xtask schema servers` starts, on ports 13306 and 15432.
A run against others sets those four variables and calls
`cargo test -p ferroan-services --lib offlineim_plugins_cross_read -- --nocapture`
directly, which is how the SQLite, MySQL 8.4 and PostgreSQL 16 legs were checked
on 9 December 2026.

## The plugin modes

`get`, `store`, `count` and `deleteold` are one `IOfflineIMData` call each. They
read a JSON object on stdin, write one JSON object on stdout, and take the
backend, the connection string and the realm from `FERROAN_OFFLINEIM_BACKEND`,
`FERROAN_OFFLINEIM_ADO` and `FERROAN_OFFLINEIM_REALM` (default `im_offline`).
They need no listener, which is why the cross-read uses them rather than the
service run.

## The OpenMetaverse probes

`OfflineIMDataUtils` converts the `BinaryBucket` and `Position` form fields with
`OpenMetaverse.Utils` and `OpenMetaverse.Vector3`, neither of which documents
what it accepts. The two probe modes read a JSON array of strings on stdin and
write one JSON object on stdout, so the rules in
`crates/ferroan-services/src/offlineim/message.rs` are read off the pinned
library rather than guessed. Neither needs a database.

```sh
DLL=.scratch/offlineim-oracle/artifacts/bin/OfflineIMOracle/release/OfflineIMOracle.dll
printf '["0a0b0c","abc","abcde","zz","0x0a0b","ab cd","1z2z"]' \
  | DOTNET_NOLOGO=1 dotnet "$DLL" hex
printf '["0,0,0","1e9,0,0","1e-5,0,0","1e40,0,0","NaN,0,0","0x1p3,0,0"]' \
  | DOTNET_NOLOGO=1 dotnet "$DLL" out
```

`hex` is `Utils.HexStringToBytes(s, true)`. It drops every character that is not
a hex digit and then reads `floor(n / 2)` pairs from the left, so it never
throws: `""`, `"0"`, `"zz"` and `"g1"` give no bytes, `"abc"` gives `AB`,
`"abcde"` gives `AB CD`, and `"0x0a0b"` gives `00 A0`. That last one is what
separates dropping first from pairing the raw text, which would give `0A 0B`.
The `true` argument reverses nothing observable.

`out` is `Utils.BytesToHexString(bytes, len, null)` and
`Vector3.Parse(s).ToString()`. The bucket hex is upper case with one space
between bytes and nothing at all for an empty array. `Vector3.Parse` takes
`NumberStyles.Float` in the invariant culture: a sign, digits, an optional point
and an optional exponent, and nothing after the third axis. It takes the word
`NaN` in any case and refuses `Infinity`, `inf`, a hex float and `1_0`. A value
past the `f32` range becomes an infinity rather than an error, so `1e40` and
`1e400` both give `∞`. `ToString` is `<x, y, z>` with F notation while the
decimal exponent is in `-4..=8` and E notation outside it, with a sign and at
least two exponent digits: `0`, `1.5`, `-2.25`, `100000000`, `1E+09`, `1E+15`,
`0.0001`, `5E-05`, `1.2345679E+17`, `∞`, `-∞` and `NaN`.

`xml` writes the document the pin's `XmlSerializer` produces for one message
text, in hex, which is how the writer's escaping was read:

```sh
printf 'a\rb\r\nc' | DOTNET_NOLOGO=1 dotnet "$DLL" xml
```

A carriage return and a CRLF pair both come out as one line feed, a tab and a
line feed pass through, and NUL, BEL, BS, VT, FF, US, ESC, U+FFFE and U+FFFF all
throw — `InvalidOperationException: There was an error generating the XML
document`. DEL and U+0080 do not. The escaping the writer test asserts was read
with the text the test carries:

```sh
printf 'a\rb\r\nc\td <&> é "quote"' | DOTNET_NOLOGO=1 dotnet "$DLL" xml
```

comes out as `<message>a\nb\nc\td &lt;&amp;&gt; é "quote"</message>`: `<`, `&`
and `>` become entities, a quote does not, and the non-ASCII character passes
through as UTF-8.

`xml-default` writes the same document for an all-default `GridInstantMessage`,
in hex, and reads no input. What it records off the serializer is that a null
string element is omitted outright — the document holds neither
`<fromAgentName />` nor `<message />` — while the null bucket still comes out
as `<binaryBucket />`. The store path never holds a null: a `STORE` whose form
omits `Message` or `FromAgentName` writes the empty string, and the empty
string serializes as the self-closing element, so the `store minimal` snapshot
in `fixtures/offlineim/service.json` is the recorded all-empty document and the
byte-for-byte comparison the replay makes against it is what checks the writer.
The verdict lives here and in `docs/found/Q425.md` rather than as a fixture,
because no port behaviour turns on the null shape: `decode` reads a missing
element as the field's default, which the fixture's sparse-element seed already
records.

## What the connector does

`OfflineIMServiceRobustConnector` registers `POST /offlineim` behind
`ServiceAuth.Create(config, "Messaging")`, so a request carrying
`X-SecondLife-Shard` is refused with `403`, `text/plain` and an empty body
unless `[Messaging] AllowllHTTPRequestIn` is set. `ProcessRequest` reads the
whole stream, trims it, parses it as a query string, requires `METHOD`, removes
it and switches on `GET`, `STORE` and `DELETE`; anything the parsers throw
becomes `BoolResult(false)`, `Util.DocToBytes`. `BaseHttpServer` trims a trailing
slash and then prefix-matches the handler key, so `/offlineim/` and
`/offlineim/extra` reach it and so would `/offlineimfoo`.