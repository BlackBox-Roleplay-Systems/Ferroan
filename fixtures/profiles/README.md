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

`service.json`'s nine envelope steps are read by
`crates/ferroan-services/src/profiles/wire/tests.rs` through `include_str!`; the
steps that reach a handler and the eighteen handlers themselves are P1.11e.
`conv.json` is read by `convert.rs`'s tests and `members.json` by the wire
layer's member tests, each through `include_str!`, so a missing file fails the
build rather than skipping the check.
