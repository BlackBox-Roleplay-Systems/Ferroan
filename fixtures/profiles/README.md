# Profiles fixtures

`service.json` is the recorded `POST /` JSON-RPC sequence the pinned
`UserProfilesConnector` answers on SQLite. It was produced by
[`tools/profiles-oracle`](../../tools/profiles-oracle/README.md) at Tranquillity
`7dbaf74dd6d4c520d31875b7e37a31fade29323a` (Pin10), against a `BaseHttpServer`
the oracle starts on loopback with the real connector registered on it. It is
not a Ferroan round trip and not a hand-written expectation.

Each step is

| field | meaning |
| --- | --- |
| `label` | what the case is for |
| `body` | the exact request body posted |
| `shard` | whether `X-SecondLife-Shard` was sent |
| `requestType` | the `Content-Type` sent; every case but the last two is `application/json-rpc` |
| `status` | the HTTP status. `-1` marks the two cases the pin answers with a 500 and no body, where the oracle could not read a reply |
| `contentType` | the response `Content-Type`, which the pin leaves at its `text/html; charset=UTF-8` default |
| `reply` | the response body, lower-case hex |
| `clock` | on a classifieds write, the `CreationDate` epoch the pin stamped |
| `expiration` | on the same, the `ExpirationDate` epoch |

`clock` and `expiration` are the only values in the file that vary between
runs: `MySQLUserProfilesData.cs` 186-201 (and the PostgreSQL and SQLite
equivalents) compute both from `DateTime.Now`, seven days out when `Flags` is
2 and 365 days otherwise. A comparison pins the Rust clock to `clock` and then
compares every other byte exactly, so a wrong duration rule still fails.

`service-mysql.json` and `service-postgres.json` do not exist yet. The
`service-mysql` and `service-postgres` modes of the oracle write them, and the
per-backend differences they would record are listed in
[docs/found/Q34.md](../../docs/found/Q34.md).

`conv.json` is a different kind of record: 65 strings and what .NET 10 makes of
each, written by `ProfilesOracle.dll conv` at the same revision and checked in
so `crates/ferroan-services/src/profiles/convert.rs` is tested against the
pinned runtime rather than against a reading of it. Each record is

| field | meaning |
| --- | --- |
| `input` | the string, which is what a column value reaches after `System.Data.SQLite` materialises it |
| `bool_try_parse` | `{ok, value}` of `bool.TryParse`, which trims whitespace and NUL and accepts only the two words |
| `int_try_parse` | `{ok, value}` of `int.TryParse` |
| `uuid_try_parse` | `{ok, value}` of `UUID.TryParse`, which leaves the zero UUID on failure |
| `new_uuid` | `{ok, value}` of `new UUID(string)`, which throws where `TryParse` refuses and keeps the first 32 hex digits |
| `convert_to_int32` | `{ok, value}` or `{ok: false, error, message}` of `Convert.ToInt32` |
| `convert_to_int16` | the same for `Convert.ToInt16`, which is the line a classified price past 32767 stops at |
| `convert_to_uint32` | the same for `Convert.ToUInt32`, which `classifiedflags` goes through before a `(byte)` cast |

The inputs are the grammar's edges rather than random text: the two words in
each case, padded with whitespace and with NUL; the int bounds and a value past
each; a UUID with and without its hyphens, short, long and non-hex; and the
number forms `Convert.To*` accepts and refuses.

`members.json` is `ProfilesOracle.dll members` at the same revision: the
`OSD.SerializeMembers` and `OSD.DeserializeMembers` forms of the six
`UserProfiles` model classes, each at its set values and at its C# defaults. It
is checked in so `crates/ferroan-services/src/profiles/wire/members.rs` is
tested against the pinned runtime rather than against a reading of it. Each
record is

| field | meaning |
| --- | --- |
| `label` | the class, and whether the case is at its set values or its defaults |
| `serialized` | what `OSDParser.SerializeJsonString` writes for the class, the members a `false`, the integer `0`, an empty string, the zero UUID or undef drops left out |
| `types` | the OSD type `OSD.SerializeMembers` reflection gives each public field, in declaration order, the fields `serialized` drops included |
| `round_trip` | what `SerializeMembers` writes after `DeserializeMembers` reads `serialized` back into a fresh instance |
| `same` | whether `round_trip` equals `serialized`, true for every case |

The defaults cases are what settles the dropping rule: a default
`UserClassifiedAdd` lists all fifteen field types but its `serialized` is
`{"GlobalPos":"<0,0,0>"}` alone, and a `UserAppData` keeps its `UserId` because
that field is a `string` holding the zero UUID's text while a `UUID` field at the
zero UUID is dropped.

`scalars.json` is `ProfilesOracle.dll scalars` at the same revision: the two
texts a Real goes out as, and the answer to a UUID text. Every value is a
literal in `ScalarCases.cs`, so the file is that mode's stdout byte for byte and
carries no clock, no database and no server. `reals` is

| field | meaning |
| --- | --- |
| `label` | the value as it is written in `ScalarCases.cs` |
| `bits` | its IEEE-754 bits in lower-case hex, which is what the Rust side rebuilds it from: a negative zero, `NaN` and the subnormal have no JSON number that round trips to them |
| `as_string` | `{ok, value}` of `OSD.AsString`, the text the reply's `id` carries when the request sent a number |
| `json` | the same of `OSDParser.SerializeJsonString` |
| `to_string_invariant` | `double.ToString(CultureInfo.InvariantCulture)`, recorded beside the two OSD answers |
| `to_string_g_invariant` | the same under the `"G"` format |

and `uuid_text` is

| field | meaning |
| --- | --- |
| `input` | the text, as a request body carries a UUID field |
| `try_parse` | `{ok, value}` of `UUID.TryParse` |
| `new_uuid` | the same of `new UUID(string)` |
| `field` | what `OSD.DeserializeMembers` leaves in a fresh `UserClassifiedAdd`'s `ClassifiedId` after reading `input` as a map member |

`as_string` and `json` are **not** the same text for the same value. Over the
thirty-two values the record shows the exponent letter's case (`1e-05` against
`1E-05`) and what an infinity is (U+221E against `Infinity`) as their only two
differences, both texts fixed from -4 to 16 and exponential below -4 and from 17
up; the writer appends `.0` to a text carrying neither a decimal point nor an
exponent, so `2.0` goes out as `2.0` and `NaN` as `NaN.0`. `field` equals
`try_parse`'s answer wherever that succeeds and the zero UUID wherever it
refuses, which is the rule `wire/members.rs` reads a UUID field through.

`service.json`'s nine envelope steps are read by
`crates/ferroan-services/src/profiles/wire/tests.rs` through `include_str!`; the
steps that reach a handler and the eighteen handlers themselves are P1.11e.
`conv.json` is read by `convert.rs`'s tests, and `members.json` and
`scalars.json` by the wire layer's member and scalar tests, each through
`include_str!`, so a missing file fails the build rather than skipping the
check.
