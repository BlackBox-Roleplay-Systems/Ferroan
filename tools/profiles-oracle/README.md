# Profiles oracle

A .NET 10 console program that runs the pinned `UserProfilesConnector`,
`UserProfilesService` and the three `UserProfilesData` plugins. Rust tests
compare those replies and rows. The program is a C# exception in
[D13](../../docs/DECISIONS.md): it has to run Tranquillity's own types and its
own HTTP server. Nothing from that checkout is copied into this repository.

`OpenMetaverse` is a NuGet package at this revision with no source in the pin,
so `OSD.SerializeMembers`, `OSD.DeserializeMembers`, `OSDParser.SerializeJsonString`,
the LitJson reader and `Vector3d.TryParse` are read here only by running them.
That is what [`fixtures/profiles/service.json`](../../fixtures/profiles/service.json)
and [`fixtures/profiles/global-pos.json`](../../fixtures/profiles/global-pos.json)
hold.

## Commands

The build needs the .NET SDK and a task-owned clone of the pin
(`FERROAN_REF`, prepared by `oracle_reference::prepare`), which
`cargo xtask profiles cross sqlite` and `cargo xtask profiles cross postgres`
check out at `.scratch/oracle-sources` before they build. Build products go under `.scratch/profiles-oracle/`, never
into the reference checkout.

```sh
# From the repository root, and both paths absolute: MSBuild resolves a
# relative `ArtifactsPath` against each project's own directory rather than
# against the working one, so a relative value scatters products beside every
# referenced csproj — the pin's included.
dotnet build tools/profiles-oracle/ProfilesOracle.csproj -c Release \
  -p:FerroanRef="$PWD/.scratch/oracle-sources" -p:UseArtifactsOutput=true \
  -p:ArtifactsPath="$PWD/.scratch/profiles-oracle/artifacts" \
  -p:GeneratePackageOnBuild=false -p:ContinuousIntegrationBuild=true \
  -p:UseSharedCompilation=false -p:NBGV_SetCloudBuildVersionVars=false
```

`NBGV_SetCloudBuildVersionVars=false` and `ContinuousIntegrationBuild=true`
are the CI shield the other oracles use; a shallow clone cannot satisfy
Nerdbank.GitVersioning's version-height walk without them, so the task clone
must carry enough history. `oracle_reference::prepare` clones the shared
checkout, and a shared checkout made with `--depth 1` carries that boundary
into the clone, so where the walk fails the task clone has to be made from the
repository URL the way `.github/actions/live-setup/action.yml` makes it —
`git clone --filter=blob:none`, which keeps every commit and fetches the trees
at checkout — and then checked out at the pin. The `version.json` blobs the
height walk reads are the only ones it needs, and the action's
`git log -m --raw --no-renames` list fetches them.

```sh
# The OSD member forms of the six model classes, printed as JSON.
dotnet .scratch/profiles-oracle/artifacts/bin/ProfilesOracle/release/ProfilesOracle.dll members
```

`members` writes one JSON object with four arrays. `members` itself gives, for
each class, `serialized` (the `OSD.SerializeMembers` text), `types` (each key's
`OSDType`), `round_trip` (the same map deserialized into a fresh instance and
serialized again) and `same`. It also runs every class at its C# defaults, which
is how the serializer's dropping of default values is observed.

The other three are about a map whose member is the wrong OSD type for the field
it lands in, because `OSD.DeserializeMembers` reads a field by the type the field
declares and coerces rather than skipping: `mismatch` is one map per class in
which every member carries the same type and records what the instance holds
afterwards, `coerce` is one row per (declared kind, form a body can carry that
field) and records the field, and `coerce_numbers` is the JSON number texts a
body can carry where an `int` field is expected, the OSD type each becomes and
the field's value after the read. A Real in `coerce` carries its `bits` as well
as its text, because `NaN` and the two infinities have no JSON number that round
trips to them.

The string forms carry the spellings that decide the text-to-number rule: the
whole infinity word with or without a sign and in any casing, which the pin takes
as a number, beside the `inf` abbreviation with or without a sign, which it
refuses and leaves the field at its default. Rust's float parse takes every one
of them, so the rule is only visible by measuring it. `"42."`, `".5"` and
`"42 "` are recorded beside them because the two sides agree on those, and a rule
measured only where it differs cannot show an agreement.

```sh
# The OSD scalar forms the wire layer writes and reads, printed as JSON.
dotnet .scratch/profiles-oracle/artifacts/bin/ProfilesOracle/release/ProfilesOracle.dll scalars
```

`scalars` writes one JSON object with eight arrays and needs no database, no
server and no stdin: every value is a literal in `ScalarCases.cs`, so the run is
deterministic and [`fixtures/profiles/scalars.json`](../../fixtures/profiles/scalars.json)
is its stdout byte for byte.

`reals` gives, for each of the thirty-two doubles, `bits`
(`BitConverter.DoubleToInt64Bits`, so a negative zero, `NaN` and the subnormal
survive the record), `as_string` (`OSD.AsString`, the text the reply's `id`
carries when the request sent a number), `json` (`OSDParser.SerializeJsonString`
of the same value) and the two .NET texts the port's own doc comment names,
`to_string_invariant` and `to_string_g_invariant`. Recording the .NET texts
beside the OSD ones is what tells a divergence from the OSD writer apart from a
reading of the wrong target: the two are not the same text.

`uuid_text` gives, for each of the thirty-one texts, `try_parse`
(`UUID.TryParse`), `new_uuid` (`new UUID(string)`) and `field` — the
`ClassifiedId` of a fresh `UserClassifiedAdd` after `OSD.DeserializeMembers` read
the text as a map member, which is the form a request body carries a UUID field
in. The thirty-six-character bodies whose hyphens are not at indexes 8, 13, 18
and 23 are there because they decide between the two readings of the rule, and
the tab, newline, NUL and space tails because they decide which characters are
trimmed.

`json_id` gives, for each of the sixteen `id` literals a request body can send,
what `OSDParser.DeserializeJson` — the call `BaseHttpServer.cs` 1433 makes — boxes
it as and what `OSD.AsString` of that value is, which is the text
`HandleJsonRpcRequests` copies into the reply's `id`. Nine are numbers spanning
.NET's exponent window and one past `double`'s range; seven are the forms that
are not a Real — a boolean both ways, an integer, a JSON string, and the `null`,
`{}` and `[]` bodies — because the handler calls `AsString` whatever the value
turned out to be, and the port's model of that call is per OSD type. A body the
reader refuses is recorded as `{ok: false, error, message}` together with
`json_exception`, whether the throw is the one type the catch clause names; that
flag is what decides between the `-32604` a caught throw answers and the 500 with
no body an escaping one does, and the array carries the literal `service.json`'s
"number past long" step already records so the mapping is checked against the
capture rather than assumed.

`osd_as_string` gives `OSD.AsString` of each OSD type a body can carry, beside
the JSON the same value writes as, with the Real's `bits` where a decimal text
would not round trip. The row that decides the port's Boolean arm is the first
one: the pin answers `"1"` and `"0"`, not Rust's word for it.

`string_bodies` gives 31 request bodies whose `v` member carries one escape form,
each recorded three ways because one is not enough: `units` is what the .NET
string holds, `utf8_hex` is what .NET puts on the wire and `serialized_hex` is
what `SerializeJsonString` gives back — all three hex or numeric, so a lone
surrogate cannot break the record's own encoding. It measures the reader's
escapes and the writer's, which are not the same rule, and it is what showed the
writer escaping less than the pin does: the pin escapes every character outside
`0x20..=0x7E` with upper-case digits.

`malformed_bodies` gives 17 bodies the handler answers for, each as the throw it
raises: the exception's full name, its message — which is what the reply's
`error.message` carries — and whether the type is the one the catch clause names.
Two read, one throws a cast that escapes the catch clause, and ten of the
fourteen caught refusals carry a message the port does not send.

`decoder_bodies` gives nine bodies in the four byte orders a request can arrive
in — a UTF-16LE, a UTF-16BE and a UTF-32LE body carrying an astral character or
an accent or a NUL, beside the two UTF-8 ones — each recorded with `body_hex`,
the bytes the pin actually read, so a test drives that body rather than one it
re-encodes. All nine read: the pinned reader honours every byte order mark, and
the rows are what shows the port's decoder is not adding a tolerance. They also
decide the reader's surrogate rejoin, because a UTF-16 body carries U+1F600 as
two units and the pin rejoins them into the one character.

The array's first run measured nothing and concluded the opposite. `Encoding`'s
`GetBytes` does not write the preamble — only `GetPreamble` carries the mark —
so every "with BOM" row went out unmarked, the pin read them as UTF-8 full of
NUL bytes and refused all six, and the record appeared to say the pin ignores
UTF-16 and UTF-32. Each row now carries `body_hex` and the test asserts a mark
is present, which is what makes a row a decoder row.

`cast_errors` gives the eight arms of the `(OSDMap)json["params"]` cast the ten
`ContainsKey` handlers make: six bodies a request can carry — each read through
the pin's own `OSDParser.DeserializeJson`, exactly as a handler sees it — plus
the `OSDUUID` form built in code (`OSD.FromUUID`), which no body can carry, and
the empty map the cast accepts. Each row carries `params_literal`, the member's
JSON text itself, so an end-to-end test puts the same value in a whole request
envelope, and the `{ok, error, message}` of the throw — `InvalidCastException`
and the pinned package's own text — which `cast_params` in
`crates/ferroan-services/src/profiles/handlers.rs` answers verbatim and
`handler_error` wraps in the server's `[BASE HTTP SERVER]:` form
(BaseHttpServer.cs 1471-1477). The arm loop in `handlers.rs` compares every
arm's text with its row, and the test in `profiles_service.rs` drives the six
bodies through `classified_delete` and compares each whole reply.

`json_id`'s `id_json` is the reply's opening for that `id`, serialized by the
pin's own writer from `OSD.FromString(AsString)`. It is recorded separately
because the two texts differ: `1e400`'s `AsString` is U+221E and the wire carries
the escape for it.

```sh
# The Vector3d.TryParse grammar a pick's GlobalPos column is read with.
dotnet .scratch/profiles-oracle/artifacts/bin/ProfilesOracle/release/ProfilesOracle.dll global-pos
```

`global-pos` writes one JSON object with three arrays and, like `scalars`, needs
no database, no server and no stdin: every value is a literal in
`GlobalPosCases.cs`, so the run is deterministic and
[`fixtures/profiles/global-pos.json`](../../fixtures/profiles/global-pos.json) is
its stdout byte for byte. It is here because `Vector3d` is a NuGet assembly with
no source in the pin, and `UserProfileModule` reads a pick's stored position
through it four times (`UserProfileModule.cs` 1040 and 1068 inside
`PickInfoRequest`, 1157 inside `GetPick`, 1334 inside a write path) at Pin10
`7dbaf74dd6d4c520d31875b7e37a31fade29323a`. The column is text, the parse decides
whether the viewer gets a (184) at all, and the position it parsed is that
packet's `PosGlobal`, so the grammar is wire behaviour.

`culture` records `Utils.EnUsCulture`'s name, its two separators, its signs and
the two `NumberStyles.Float` bits the refusals rest on — `AllowHexSpecifier` and
`AllowThousands` both false. That is what makes `0x10` and `1,000` refusals
rather than numbers, and it is the culture the port has to assume rather than the
invariant one.

`doubles` gives, for each of the fifty-one components, whether
`double.TryParse(text, NumberStyles.Float, Utils.EnUsCulture)` took it and the
`bits` of the value when it did. Nine rows are the infinity word in every case
and sign, which the invariant culture takes and en-US refuses; five are the `nan`
word, all five recorded as `fff8000000000000`, which is .NET's `Double.NaN` — the
**negative** quiet NaN — and not the positive one Rust's parser answers. Those
five are the reason the port matches the word itself rather than the parse.

`rows` gives, for each of the eighty texts, whether `Vector3d.TryParse` took it
and the three components' bits. Each row also carries `units`, the UTF-16
code-unit count the pin's scan and its five length guards are arithmetic on,
beside `runes`, the count a character-counting port would use. Two rows differ —
`😀<1,2,3>` at nine units and eight runes, which the pin takes, and `<😀,1,2>` at
eight and seven, which it refuses — and they are recorded because they show the
choice between the two counts is not observable here: every guard compares two
indices the same scan produced, and every separator the scan looks for is ASCII,
so no slice ever lands inside a surrogate pair. `crates/ferroan-region/src/global_pos.rs`
is matched against all eighty rows and all fifty-one grammars, by bits.

```sh
# The four reads Q860's review turned on, measured at the pin.
dotnet .scratch/profiles-oracle/artifacts/bin/ProfilesOracle/release/ProfilesOracle.dll reads
```

`reads` writes one JSON object with eight top-level keys — the five arrays
`applied`, `ids`, `order`, `pairs` and `uri`, and `pin`, `culture` and `runtime`
beside them — and, like `scalars` and
`global-pos`, needs no database, no server and no stdin: every value is a
literal in `ReadsCases.cs`, so the run is deterministic and
[`fixtures/profiles/reads.json`](../../fixtures/profiles/reads.json) is its
stdout byte for byte. It measures the four reads this row's review turned on —
what `OSD.DeserializeMembers` leaves on an object a reply does not answer, what
`AsUUID` answers for a row id that is not one, the order `LLClientView.cs`
4387's `string.Compare` puts a pick list in and the cut at 4389 takes from it,
and what `new OSHTTPURI(ProfileServiceURL, true)` answers for a text
`Initialise` accepts or refuses. Three of the four are in the
`utopiaskye.openmetaverse` NuGet package and have no source in the pin, so — as
`scalars`, `members` and `global-pos` already record — running them is the only
way to read the behaviour. `OSHTTPURI` is the other way round: it is pin source
at `GridInfo.cs` 47-175 and is read as well as run, and the run is what shows
what its constructor answers for a text that is not a URI, which the source
settles by the `catch` at 96-101 rather than by a number.

`pin`, `culture` and `runtime` come first and are what make the two collation
arrays readable. `order` and `pairs` install the region's own culture before they
compare, the way `ProcessSetupService.cs` 31-35 does for a real region —
`Culture.cs` 84 builds `new CultureInfo("en-US", false)` and 99-107 put it on
the current thread and on `DefaultThreadCurrentCulture` — so a `string.Compare`
with no culture argument is an en-US compare and not the host shell's. The
runtime is recorded beside them because an en-US compare is an
ICU-version-dependent fact, for the reason `tools/culture-oracle` pins its own.

`applied` is what `OSD.DeserializeMembers(ref parameters, resultmap)`
(`JsonRpcRequestManager.cs` 120, the call every object-shaped request in the
module goes through) leaves on a request object the reply does not answer, over
five shapes of it. The first is the one `PickInfoRequest`
(`UserProfileModule.cs` 1052-1067) builds: `new UserProfilePick { PickId,
CreatorId }` passed by `ref`, read back off the same object and its `GlobalPos`
parsed, so the recorded missing-pick reply at `fixtures/profiles/service.json`
156 — `GlobalPos` and nothing else — leaves the two identifiers the request
carried. That is what decides between merging the reply over the request and
reading it into a fresh instance, where the same reply answers two zero UUIDs
and the (184) carries neither.

`ids` is what `m["pickuuid"].AsUUID()` (`UserProfileModule.cs` 941, and
`m["classifieduuid"]` at 580) answers for a row whose id member is not a UUID
text, over nine rows read off a body the JSON reader parsed rather than off
`OSD.FromString` as `fixtures/experience/write.json`'s coercion arm measures it:
bad text, an empty text, an integer, a boolean, an array, a map, a row with no
id member at all and two rows that are a UUID text, each carrying the name it
answers and the throw's name. No row is seeded with a JSON `null` member, and
the empty text is the one that reads like one: the reader boxes `""` as an
`Unknown` OSD, which `OSDParser.SerializeJsonString` writes back as `null`, so
the recording carries `"member": null` and `"member_type": "Unknown"` for that
row rather than the two empty quotes it was seeded with. The throw's name is
empty for all nine, and the zero UUID is what every one but the two texts
answers — so a bad stored id costs that row its identity and keeps the row,
which is the rule `wire/members.rs` reads a UUID field through and the reason a
(178) answered from a SQLite store can carry a zero pick the viewer cannot open.
The absent row records one member beside the rest, `indexer`: what the pin's own
unguarded indexer answers for a row with no id member is `null` and not a throw.
The one exit inside the loop that loses every row read before it is a row that
is not a map at all, because the send sits after it.

`order` is the permutation `spicks.Sort((a, b) => string.Compare(a.Value,
b.Value))` (`LLClientView.cs` 4387) produces under that culture, before and
after the twenty-pick cut at 4389 with `Constants.MaxProfilePicks`
(`Constants.cs` 41), over six name sets: the four names the review named,
twenty-three names with the case pair past the cut, twenty-four with it at the
cut, the mixed-case name at the twentieth position, the second review's boundary
case — twenty-one picks named `01`–`19`, `Alpine` and `azalea`, where `Alpine` is
in the twenty and `azalea` is not — and the third review's, the same twenty-one
picks with `Éclair` and `Elm` in the two places the cut lands between, where
`Éclair` is in the twenty and `Elm` is not. `List.Sort` is an unstable
introsort, so the permutation is recorded and not only the pairwise answers —
names the culture calls equal can come out in either order. Five of the six
answer a different twenty, or for the first a different order, than UTF-8 byte
order does, and the sixth is the one the rank tables got wrong: U+00C9 is
0xC3 0x89 and sorts after `Elm`'s 0x45 under bytes, while the culture sorts it
before on the `c` against the `l`.

`pairs` is the same comparator one pair at a time over 586 whole pick names —
274 less, 280 greater and 32 equal, nine of them of different text — beside the
ordinal and the ignore-case answers. The rows are the faces the three reviews of
this item named — upper and lower case, precomposed and decomposed accents,
digits, spaces, hyphens and apostrophes, punctuation, control characters, other
scripts, one name the beginning of the other, an emoji — beside a systematic
cross product of the 23 atoms a pick name is built from, a pair the faces
already hold not recorded twice, so the 586 rows are one answer each and the
count is the count of answers. `apple` against `Apple` is -1 where the ordinal is
32, which is the case difference the culture weighs and the byte order does not.
The ignore-case column is `string.Compare(left, right,
StringComparison.CurrentCultureIgnoreCase)`, and over the 586 rows it answers
**Equal for the twelve the runtime answers non-zero** — `apple` against `Apple`
at -1 and the five other orderings of `apple`, `Apple` and `APPLE`, `A` against
`a`, `ﬁle` against `file`, `Ⅻ` against `XII` and `²` against `2` all at 1, and
`Éclair` against `e` + U+0301 `éclair` at 1 and at -1 — so it collapses the very
difference the runtime keeps. It is recorded for that reason and not because any
port reads a fold off it: nothing in `crates/ferroan-client` compares
case-insensitively any more.
[D-Q860-the-twenty-pick-cut-reads-the-recorded-culture-order](../../docs/decisions/D-Q860-the-twenty-pick-cut-reads-the-recorded-culture-order.md)
names the crate the port compares whole names with, the fifteen settings measured
over these rows and what still differs.

There is no `ranks` section. Until the third review of Q860 this object held two
tables the port weighed names with — `sorted`, the 1,932 code points of the
twenty blocks in the order the runtime gave them with the 258 ties over 170
distinct code points broken by the code point, and `folded` with `folded_count`,
the 476 of those code points whose case the installed culture changes — and a
rank per single character cannot answer `Éclair` against `Elm`, which the runtime
decides on the `c` against the `l` and not on the accented initial. The tables
are gone with `Ranks` and `Blocks` and with the comparator that read them, and
[q860-pick-order-collation.md](../../notice/q860-pick-order-collation.md)
records what replaced them and what it costs.

`uri` is `new OSHTTPURI(ProfileServiceURL, true)` (`UserProfileModule.cs` 297,
`GridInfo.cs` 57-102) over the eight texts `Initialise` accepts and refuses —
the loopback and `localhost` forms, an upper-case scheme and host, a path and a
query, an `ftp` scheme, a text that is not a URI and the empty text — and
records the four members `UserProfileModule.cs` 302 writes back into
`ProfileServerUri` beside `valid_host`, `resolved_host` and the throw's name.
Seven of the eight are literal facts; the `.invalid` host carries what this
machine's resolver answered, and RFC 6761 is what makes that name the one that
cannot resolve.

```sh
# What the pin's own handler does to a redirect, which hop it follows and which
# it hands back.
dotnet .scratch/profiles-oracle/artifacts/bin/ProfilesOracle/release/ProfilesOracle.dll redirects
```

`redirects` (Q860's review) measures the pin's redirect policy instead of reading
it out of `WebUtil.cs`, and writes
[`fixtures/profiles/redirects.json`](../../fixtures/profiles/redirects.json).
Like `reads` it needs no database and no stdin, but it does own loopback
listeners: a source per case, cleartext or over a self-signed certificate the
probe mints at run time with `CertificateRequest`, and a destination answering
the canned envelope. Each drives the pin's own chain into them —
`WebUtil.PostToService` (511–514) into `ServiceOSDRequest` (584–696) into
`GetNewGlobalHttpClient` (278–285) and the `SharedSocketsHttpHandler`
`SetupHTTPClients` built (213–214) — so the answer is the handler's and not a
model of it.

Before it measures anything the run asserts the handler it is about to use
carries `AllowAutoRedirect = true` and `MaxAutomaticRedirections = 10`, and
throws otherwise, so a pin that changed either fails the run rather than
recording a different handler's answer. The `handler` object names the source,
the builder and the consumer of those settings and records the rest of them
beside — decompression, the connect timeout, cookies, pre-authentication, the
proxy, the connection cap and the two pool lifetimes — including the two
certificate settings, `verify_certificate_chain` and
`verify_certificate_hostname`, both `false` at the pin.

`hops` carries five rows, each a source answering the 3xx once and a 500
afterwards and a destination answering the envelope: HTTPS to HTTP and HTTP to
HTTP over a 307, HTTP to HTTP over a 302, HTTP to HTTPS and HTTPS to HTTPS. A
row records `requests_to_source`, `source_failures`, `received_by_destination`,
`destination_failures`, whether the hop was followed, what the caller was handed
and — where the destination was reached — the method, path, content type,
connection, body and body length it saw. The row the fixture exists for is the
first: a secure source answering a 307 whose `Location` is cleartext leaves the
cleartext destination with `received_by_destination: 0` and
`destination_failures: 0`, so refused and not unreachable, and hands the caller
the 307 back as `ErrorResponseMap` (`WebUtil.cs` 869–877), whose `Success` is
the text `"False"` and not the boolean a success answers. The other four are
followed, the 307 with the POST and its 56 bytes and the 302 as a GET with
nothing — which is what `tower-http` 0.6.11 `follow_redirect/mod.rs` 274–282
does to a 301 or a 302, so `reqwest` needs no divergence for it.

`chains` carries two, a source redirecting to itself and answering a 500 past
forty requests, cleartext and secure. Both reach **eleven** requests to the
source: the configured URL and every hop are visited, so ten are followed and
the eleventh is refused, which is `MaxAutomaticRedirections = 10` counted the
way `reqwest::redirect::Policy::limited` counts it and not the way a count of
hops alone would.

The ports are ephemeral, nothing in the recorded text carries one, and the file
was installed only after two runs were shown to agree byte for byte.
`crates/ferroan-region/src/profiles.rs` reads it through `include_str!` in two
tests, and what neither of them can do is show the rule being *reached*: the
predicate is still the predicate and the recording still says what the pin said.
A third test there does, `a_secure_redirect_down_to_cleartext_reaches_nothing`,
by standing up a secure source of its own — a self-signed certificate generated
at run time with `rcgen` and never committed — and counting what reaches the
cleartext destination the 307 points at. This recording is still the only witness
for what the .NET runtime does; that test is the witness for what Ferroan's
configured client does with the rule the recording names.

```sh
# One IProfilesData call against a database Tranquillity already migrated.
FERROAN_PROFILES_BACKEND=sqlite FERROAN_PROFILES_ADO='Data Source=/tmp/x.db;Version=3;' \
  dotnet .../ProfilesOracle.dll get < input.json
```

`get` and `store` read one JSON object on stdin and write one on stdout.
`FERROAN_PROFILES_BACKEND` is `sqlite`, `mysql` or `postgres`; the connection
string stays in the environment and is never printed.

`get`, `store` and `conv` each read their stdin body in fixed pieces and
refuse it past 1 MiB, so the cap binds before the buffer does: the store
refuses a row whose text passes that many bytes (`profiles.row-bytes`), and a
body larger than it is not one the store would answer.

`get` takes `creator`, `user`, `target`, `target_two`, `pick`, `tag`,
`classified_info` and `classified_info_two`; each key it finds becomes one entry
of the reply, in `Store.Read`'s own order. Every model entry carries `found`,
the `result` the plugin wrote into, `member` (the `OSD.SerializeMembers` text)
and `fields` (every public field of the model with its value, in declaration
order). `fields` is what the store cross-read compares: `SerializeMembers`
leaves out a member whose value is false, 0, the empty string, the zero UUID or
the undef, so it cannot show which of those a field holds. The one field the
class leaves null, `UserProfileNotes.Notes`, is left out of `fields` as well.

`store` takes `classified`, `classified_two`, `pick`, `pick_two`, `note`,
`note_two`, `properties`, `interests`, `preferences`, `set_app_data`,
`delete_classified` and `delete_pick`, and runs them in that order. The reply
carries one bool per write — `classified_updated`, `classified_two_updated`,
`pick_updated`, `pick_two_updated`, `note_updated`, `note_two_updated`,
`properties_updated`, `interests_updated`, `preferences_updated`,
`app_data_set`, `classified_deleted`, `pick_deleted` — and the cross-read
compares all twelve with the answers the Rust store gives for the same script,
because two databases holding the same wrong rows would otherwise pass. The
`_two` keys exist so one run carries a classified whose price overflows
`Convert.ToInt16` beside one that does not, a pick that survives beside the one
it deletes, and a note that is written beside the one whose empty text takes the
delete path.

```sh
# Every cell of the six UserProfiles tables, with the storage class and the CLR
# type System.Data.SQLite gives each one.
FERROAN_PROFILES_BACKEND=sqlite FERROAN_PROFILES_ADO='Data Source=/tmp/x.db;Version=3;' \
  dotnet .../ProfilesOracle.dll dump

# The same six tables over Npgsql, scoped to the ids the run owns.
echo '{"owned": ["34c00000-0000-4000-8000-000000000001"]}' \
  | FERROAN_PROFILES_BACKEND=postgres \
    FERROAN_PROFILES_ADO='Server=127.0.0.1;Port=15432;Database=ferroan;User Id=ferroan;Password=ferroan;SSL Mode=Disable;Pooling=false' \
    dotnet .../ProfilesOracle.dll dump
```

`dump` reads the tables through the driver the pinned plugin opens for the
backend `FERROAN_PROFILES_BACKEND` names and not sqlx. On SQLite that is
`System.Data.SQLite` and the mode needs no stdin. On PostgreSQL it is
Npgsql 10.0.4 and the body names the ids the run owns —
`{"owned": [ids]}`, at most 256 entries of at most 64 characters, every one
a uuid the driver can bind — because the server is shared and the dump scopes
itself to one creator's rows. Each table is scoped by the uuid key its owner
column is: `creatoruuid` for `classifieds` and `userpicks`, `"UserId"` for
`userdata` and `useruuid` for the other three. It reports `columns`, `rows`
(each with `$types`, SQLite's own `typeof()` of the column, and `$clr`, the type
the value was materialised as), `truncated_rows` and `missing`, bounded at 64
rows, 32 columns and 4,096 text bytes per cell. It exists because `IProfilesData`
cannot show a `usersettings` row at all on SQLite — `GetUserPreferences` throws
before it reads one — and cannot show whether `toppick` holds the integer 0 or
the text `"0"`, which is the whole of the SQLite pick defect: a stored 1 and a
stored 0 both parse to false. A SQL NULL is `{"$null": true}`, because the JSON
object indexer drops a null.

```sh
# The same six tables on the shared MySQL server, scoped to the ids the run
# owns through stdin.
FERROAN_PROFILES_BACKEND=mysql FERROAN_PROFILES_ADO='Server=127.0.0.1;Port=13306;...' \
  echo '{"owned": ["<uuid>", ...]}' | dotnet .../ProfilesOracle.dll dump
```

With `FERROAN_PROFILES_BACKEND=mysql` the `dump` reads through
`MySqlConnector`, the driver the pinned MySQL plugin opens, and takes the body
`{"owned": [ids]}` on stdin: at least one id, at most 256 non-empty strings of
at most 64 characters each. Each table's statement is scoped by its owner
column — `creatoruuid` for `classifieds` and `userpicks`, `UserId` for
`userdata`, `useruuid` for `usernotes`, `userprofile` and `usersettings` — with
one bound parameter per id, so neither the ids nor the column names are ever
spliced into the statement text. The scope is what a shared server needs: the
run's rows live beside other lanes' rows. Every cell is recorded with the CLR
type the driver materialised it as — what decides the plugin's hard `(string)`
and `(int)` casts and the connector's Guid handling: strings, numbers and bools
plain, a `byte[]` as `{"$blob": base64}`, a SQL NULL as `{"$null": true}`, and
everything else as `{"$type": FullName, "$text": ToString()}`, so a `char(36)`
cell reads as `{"$type": "System.Guid", "$text": ...}`. The bounds are the
SQLite dump's (64 rows, 32 columns, 4,096 bytes a cell) and each row carries
`$clr` the same way.

```sh
# One classifieds fill replayed statement by statement, recording each cell's
# CLR type and value or the throw that ended it.
FERROAN_PROFILES_ADO='Server=127.0.0.1;Port=13306;...' \
  echo '{"id": "<classifieduuid>"}' | dotnet .../ProfilesOracle.dll mysql-fill
```

`mysql-fill` replays `GetClassifiedInfo`'s fill one statement at a time under
its own guard, because the plugin's catch swallows the exception that stops the
fill and the return value cannot show which statement stopped it; the record
names each statement, the cell's CLR type and value, and the throw that ended
it. The `FormatException` a malformed `char(36)` Guid raises in the reader —
before the plugin's own conversion code runs — is what this mode measures
(`docs/found/Q34b.md`'s P8). The body is `{"id": ...}`, a non-empty string of
at most 64 characters.

```sh
# The .NET grammar the store's conversions follow, over inputs it reads on stdin.
dotnet .../ProfilesOracle.dll conv < inputs.json
```

`conv` reads a JSON array of at most 256 strings and writes one object per
string with the answer of `bool.TryParse`, `int.TryParse`, `UUID.TryParse`,
`new UUID(string)`, `Convert.ToInt32`, `Convert.ToInt16` and `Convert.ToUInt32`,
each as `{ok, value}` or `{ok: false, error, message}`.
[`fixtures/profiles/conv.json`](../../fixtures/profiles/README.md) is the
recorded run, and `crates/ferroan-services/src/profiles/convert.rs` is checked
against it.

```sh
# The HTTP sequence: a real BaseHttpServer with the real connector on it.
dotnet .../ProfilesOracle.dll service generate <pin> <port> fixtures/profiles/service.json
dotnet .../ProfilesOracle.dll service verify   <pin> <port> fixtures/profiles/service.json
```

`service`, `service-mysql` and `service-postgres` take
`generate|verify <pin> <port> <fixture>`. The oracle starts
`BaseHttpServer` on loopback, builds a `UserProfilesConnector` from an INI
section, and POSTs each case to `/` with `Content-Type: application/json-rpc`
sent the way `WebUtil.MakeGridRequest` sends it. `generate` writes the fixture;
`verify` fails when a fresh capture differs from the committed file — which is
expected against the committed `service.json`, because the classifieds writes
stamp `DateTime.Now` into six steps' replies and the wall clock of a later run
differs. `cargo xtask profiles service-verify` (Q34e) is the task that compares
against that file: it records a fresh capture, replays it through the Rust
service, and compares the two with the stamp numbers masked and the expiration
arithmetic compared. The
MySQL and PostgreSQL modes need the containers `cargo xtask schema servers`
resets and the `FERROAN_PROFILES_ADO_MYSQL` / `FERROAN_PROFILES_ADO_POSTGRES`
connection strings; they clear the six tables first.

```sh
# The observations the HTTP sequence carries none of: one server, five phases.
dotnet .../ProfilesOracle.dll trust generate <pin> <port> fixtures/profiles/trust.json
dotnet .../ProfilesOracle.dll trust verify   <pin> <port> fixtures/profiles/trust.json
```

`trust` takes the same `generate|verify <pin> <port> <fixture>` and answers the
two questions Q34e's first-pass review raised, the strict-constructor question
its review round raised, and the cast-envelope question the first-pass review at
`eed336ec2c` raised, on one loopback `BaseHttpServer` in five phases. Phase one
posts before any connector touches the server, so its JSON-RPC handler table is
empty. Phase two constructs the connector a section that is not enabled builds —
whose constructor returns at `UserProfilesConnector.cs` 71-75, before the plugin
loads and before 88-105 registers the eighteen names — and posts the same body
again. Phase three constructs the enabled connector and posts three bodies
carrying `__opensim_remote_address` or `__opensim_llhttprequest`, the two keys
`BaseHttpServer.cs` 1459-1460 places, in the body itself; one of the three is
sent with the `X-SecondLife-Shard` header. Phase four posts the five
strict-constructor sites — each reads its key with
`new UUID(request["<key>"].AsString())`, `UserProfilesHandlers.cs` 88, 145,
199, 277 and 499 — with the key absent, and `avatarclassifiedsrequest` once
more with a key present whose text is not a UUID. Phase five posts the six
non-map `params` bodies `fixtures/profiles/scalars.json`'s `cast_errors` array
carries (`ScalarCases.CastBodies`, the same literals) to `classified_delete`,
whose hard `(OSDMap)` cast (`UserProfilesHandlers.cs` 144, after the
`ContainsKey` check at 137) throws the `InvalidCastException` for each. Every
body of phases four and five is refused before the store is reached, and the
recorded reply is the whole `-32604` envelope the server's catch
(`BaseHttpServer.cs` 1471-1477) formats, so the Rust replay compares the pin's
own answer byte for byte instead of a text built from the fixture's pieces —
and, for the cast six, instead of a string the test formats from its own reading
of the catch.

The first two steps are byte-identical, which settles what a disabled section
leaves the server answering: 200 with `-32600` "No handler defined for", and not
a 404 — `HandleRequest` takes every request whose path is `/` before any handler
table is consulted (`BaseHttpServer.cs` 639-667), and the 404 belongs to the
other arms of that switch, which `service.json`'s two typed steps record. The
forged three are the replacement measurement: on each, the forged value and the
dispatch's own value have opposite answers, so the recorded reply says which one
`AuthorizeJsonRpc` read. No step carries a wall-clock stamp, so `verify` is a
whole-file compare and `cargo xtask profiles trust-verify` compares the replies
as recorded.

Every call comes from the loopback, which the trust list answers without a
settings entry (`ControlPlaneAccess.cs` 139), and a recording that reached a
non-loopback peer would change with the machine it ran on, so the untrusted half
of the question is not measured here: `crates/ferroan-services/tests/profiles_service.rs`
posts the same three bodies from `10.1.2.3`, and the answers it asserts rest on
these three steps plus the two lines that produce the value — 1459-1460 read the
socket's remote endpoint and the shard header, never the body.

```sh
# What the pinned handler puts on the wire for a bot's profile (Q885).
dotnet .../ProfilesOracle.dll botprofile > fixtures/profiles/botprofile.json
```

`botprofile` takes no arguments and writes one object to stdout
(`BotProfileCases.cs`). It is one of two modes here that measure a *packet* rather
than a reply body, a grammar or a row — `userinfo`, further down, is the other, and
a third, `picker`, reaches the wire by a different seam: it builds the pinned
`UserProfileModule`, a scene holding the presences the eight cases need, and the
pinned `LLClientView` whose `LLUDPServer.SendPacket` (687-709) the capture
overrides and collects, then runs `RequestAvatarProperties` (1629) once per case
and records both datagrams the arm raises — `AvatarPropertiesReply` (171) and
`AvatarInterestsReply` (172) — in the plain and zero-coded forms the sender can
write, each field read back out of it by name. The two forms are the capture's
own serialisation of the collected packet (`BotProfileCases.cs` 357-371):
`packet.ToBytes()` (705), then the zero coder — the capture's
`Helpers.ZeroEncode`, the pin's own `LLUDPServer.ZeroEncode` declared at 711 and
called at 777. The final send is never reached: the override replaces
`SendPacket` whole, so `SendPacketData` (763), which calls `SendPacketFinal`
(1077) at 828, never runs. Four cases are bots the arm answers and four are
controls that send nothing: a zero id, a child presence, a presence that is not
a bot and no presence at all. Beside them the run records seven rows of
`Utils.StringToBytes` at the two widths this route uses and six instants with
the `en-US` text `DateTime.UtcNow.ToString()` answers for each, because the
birth field is formatted under the culture the region installs
(`ProcessSetupService.cs` 31-35) and the recording has to say which.

Unlike `service` and `trust`, `verify` is not a mode: the recording carries no
wall-clock stamp — `BornMs` is a fixed constant — so a fresh run is compared
against the committed file as a whole, and both `fixtures/profiles/botprofile.json`
and `fixtures/profiles/conv.json` were re-run byte-identical after
`BotProfileCases.cs` joined the project. Three of the four controls record
`threw: NullReferenceException`, and all three throws are one and the same thing
— the probe's harness rather than the pin's behaviour. None of them dereferences a
null `FindPresence` answer: the NPC arm's two tests are `p is not null` and
`p.IsNPC` (`UserProfileModule.cs` 1648, with `FindPresence` at 1957-1964), so a
null presence and a presence that is not a bot each fall past the arm rather than
crash in it, and all three go on to the profile-service path and reach
`m_userManagementModule.IsLocalGridUser` (1708) with the module the probe never
sets. What the four owe the wire is the same — nothing — and that is all their
empty captures establish; the zero id is the one control stopped by the pin's own
early return (1631-1636).
```sh
# What the pinned region posts for the four writes a viewer's packet asks for (Q905).
dotnet .../ProfilesOracle.dll writes > fixtures/profiles/writes.json
```

`writes` takes no arguments and writes one object to stdout
(`WritesCases.cs`). `botprofile` records one read; this records the four writes a
viewer's packet asks for — `UserProfileModule.NotesUpdate`
(`UserProfileModule.cs` 1438-1470), `ClassifiedDelete` (828-860), `PickDelete`
(1352-1383) and `UpdateUserPreferences` (1487-1507) — and for every call it records
**the outgoing service call and what the viewer got, silence included**: the
endpoint, the JSON-RPC method, the whole posted body, then the (135) or the (178)
the pinned `LLClientView` built, or nothing. The post is read off the wire and not
off the module. Two loopback `BaseHttpServer`s stand in for the grid's two profile
endpoints — the region's own `[UserProfiles] ProfileServiceURL`, which the local
branch of `GetUserProfileServerURI` (1918-1934) answers with, and a visitor's home
`ProfileServerURI` server URL, which the foreign branch answers with through
`UserManagementModule.GetUserServerURL` (893-959) — and each carries the four method
names the pin's own connectors register (`UserProfilesConnector.cs` 91-101 and
`LocalUserProfilesServiceConnector.cs` 137-147). What answers is therefore the pin's
own route, `BaseHttpServer.cs` 639-701 and the JSON-RPC table at 1426-1495, and a
recorded post is one the region sent with the `application/json-rpc` 659-668 asks
for. The endpoint recorded is the pin's server and not a socket this file speaks HTTP
to; the ports are chosen at run time and so are not recorded. `request_headers`
records the four names `OSHttpRequest.Headers` (85) carries on each post —
`content-type` and `opensim-request-id`, which `WebUtil.cs` 632-633 and 649 set, and
`remote_addr` and `remote_port`, which the listener carries — sorted so the list does
not depend on the order the listener filled them in, and cut at `MaxHeaderNames`
(152, 32) with the cut recorded beside it. `Connection`, which `WebUtil.cs` 640-647
sets on every post, is in neither that collection nor a property any of the four
handlers reads, so what the client put on the wire for it is not observable from
here; `content-length` is read off `OSHttpRequest.ContentLength` (60-64) and not off
it either.

The rows separate on three axes and the file names each. Locality is the pin's own
and not a stub's: `m_userManagementModule` is a real `UserManagementModule` whose
cache holds the account service's users, so nineteen rows are a resident, four a
visitor whose arrival carried a home profile address and four one that carried none —
which is what 1918-1934's two answers and the empty-URI return each of the four
handlers has (831, 1355, 1460 and 1497) turn on, and it decides both which endpoint
the post reaches and whether the handler runs at all. The presence graph makes one
row a root NPC, its neighbour a child NPC and a third an arrived resident, because
1445-1450's `FindPresence` question (1957-1964) is the one guard `NotesUpdate` has
and a child agent answers null from it exactly as no row does. The service's answer
takes five shapes, and the fifth — a bare reply with neither a `result` nor an
`error` — is the one this mode exists for: `avatar_notes_update` and
`user_preferences_update` reach `JsonRpcRequestManager.cs` 65's `ref object`
overload, which requires a `result` (113-118), while `classified_delete` and
`picks_delete` reach 142's `ref OSD` overload, which tests only `error` (174-179)
and otherwise assigns the reply and returns true (182-183). The same bytes are a
failure to one pair and a success to the other, `rpc_overloads` is the measured row
that says which is which, and no reading of the module settles it.

Twenty-seven scenarios: nine notes, six classifieds, seven picks, five preferences.
Twenty post and seven post nothing; `sent` is empty on fourteen, `["alert"]` on
eight and `["picks_reply"]` on five, and `threw` is null on every row — which
`Observe` now refuses to let stand rather than merely records, because a handler
that threw on a scenario asking for no post leaves `posts`, `sent` and `packets`
empty exactly as the refusal the handler would have answered with does, so the row
would carry a silence that is not one. The post-count guard beside it had already
caught the half where the scenario asked for a post. Each carries
`cache_before` and `cache_after`, which is what makes the classified delete's effect
on cached picks a measurement rather than a claim —
`picks-local-success-leaves-the-other-picks` seeds three picks, deletes one and
records the two survivors with their names and ids. The (135) rows are
`SendAgentAlertMessage` (`LLClientView.cs` 3232-3244) read back out of the captured
datagram: its type, its `modal`, its sender and `message_hex`, the bytes
`StringToBytes256` made of 3241's text terminator included, with `message_text` that
text decoded — so a non-modal alert carries the leading slash 3237-3238 prepends and
the one modal row (`Please change classifieds on your home grid`, 836's `true`) does
not. The (178) rows are `SendAvatarPicksReply` (4374-4409): the reply's own two ids,
its `data_count`, and its rows in the order the reply carries them.

`module_state` records what the run had to establish by hand, because
`UserProfileModule.Initialise` (275-315) reaches `MainConsole.Instance.Commands` at
310-313 and that static field is unset (`MainConsole.cs` 32, 34-38), so it throws at
301 before 314 sets `Enabled`; the two fields it would have left are set here and
297-304's canonicalisation is measured under `uri_form`. `id_mask` says how the
posted `id` is handled — `UUID.Random().ToString()` at 844, 1362, 1464 and 1501,
replaced by a 36-character placeholder of the same length, with `id_masked` on each
row saying the replacement matched exactly once. With no clock and no port in the
file a fresh run is a whole-file compare, and two runs of the committed build are
byte-identical to each other.



```sh
# What the pinned LLClientView writes for a viewer's (26) (Q920), and what the
# pinned search produces for that viewer's query (Q953). Build first with the
# command under "Commands" above; the run needs no database, server or stdin, and
# reads a clock inside two bounded waits, so two consecutive runs are a
# whole-file compare apart from the four stamp figures the recording names.
dotnet .scratch/profiles-oracle/artifacts/bin/ProfilesOracle/release/ProfilesOracle.dll picker \
  > fixtures/avatar-picker/picker.json
```

`picker` takes no arguments and writes one object to stdout (`PickerCases.cs`).
It is the second mode here whose product is a *datagram* rather than a body, and
the seam differs from `botprofile`'s in the way that decides everything else.
`botprofile` overrides `LLUDPServer.SendPacket` (687-709), which is `virtual`.
`LLClientView.SendAvatarPickerReply` (3096-3160) does not go through
`SendPacket`: it hand-writes the datagram — the ten bytes of
`AvatarPickerReplyHeader` (3089-3094) copied at 3102, `m_agentId.ToBytes(data,
10)` at 3103, `QueryID.ToBytes(data, 26)` at 3104 — and hands each buffer to the
three-argument `SendUDPPacket` (912-922) at 3110, 3141 and 3158. That overload is
not `virtual`, `LLUDPClient` is sealed (60) and `AvatarPickerReplyPacket`, which
exists in the NuGet package with ID 28, is never constructed, so there is nothing
to override and no packet object to serialise. The capture instead fills
`LLUDPClient.m_packetOutboxes` (156) the way that class's constructor does at
226-236, which makes `EnqueueOutgoing` (513-528) answer true for
`ThrottleOutPacketType.Task` (category 4 of 8) and so keeps `SendPacketFinal`
(1077) unreached: no socket, no sequence number over bytes 1-4, no ACK block, no
buffer freed. The queues are drained afterwards in the order they were filled,
the same read `tools/compressed-split-oracle/Program.cs` 445-465 (`TaskDatagrams`)
makes of them; that oracle records `ProcessEntityUpdates` at a different pin and
never calls `SendAvatarPickerReply`, so only the drain is shared. Every object is
built with `RuntimeHelpers.GetUninitializedObject` and reflection, as the other
modes do.

The recording exists because the pin's split rule is its own. The flush test at
3137 is `pos >= LLUDPServer.MAXPAYLOAD - 120`, 1080 against `MAXPAYLOAD = 1200`
(`LLUDPServer.cs` 239), and a flush that is not the last user's re-arms from a
copy of the first 42 bytes with `pos = 43` and `count = 0` (3142-3151).
`crates/ferroan-protocol/src/split.rs` packs with `TRIGGER_MARGIN = 20` and
per-section counts, so a Ferroan round trip settles nothing about where this reply
breaks. `AvatarPickerReply` is `Unencoded`
(`crates/ferroan-protocol/message_template.msg` 563), which is also why the
three-argument overload has no `zerocode` parameter and never reaches `ZeroEncode`
— only the five-argument one at 896-910 does, at 900 — so the file carries the
plain bytes only and `zerocoded` is false throughout.

Sixteen cases cover the reply's shapes and its bounds: the zero-user early return
at 3106-3112; the name write at 3121-3127 and 3128-3134 over an ordinary pair, an
empty first name, an empty last name, both empty (the 18-byte minimum record that
decides how many users fit before the split), a multi-byte pair, an astral pair,
a name whose `StringToBytes` array is exactly 255 bytes and one whose array is
256, where `(byte)256` at 3122 writes 0 while the guard at 3123 is true and the
`BlockCopy` at 3125 still copies all 256 — recorded as the pin writes it, and
nothing in the file repairs it; three NUL shapes; and a 4100-unit name whose
`BlockCopy` raises `ArgumentException` past the 4096-byte buffer, the case
recording the exception text and zero datagrams because the mode must not throw.
Three are the split: 27 users give 1083 bytes at count 26 and then 83 at count 1,
with `prefix42_hex` on every datagram and `prefix_matches_first` true on every
continuation; 26 users put the flush on the last index, where 3142 is false, so
one datagram and no second; and 300 users of the 18-byte minimum fire it five
times at indices 57, 115, 173, 231 and 289, five datagrams of 1087 at count 58
and a tail of 223 at count 10. That last case is also the answer to whether
`(byte)count` can wrap: the largest count byte anywhere in the file is 58, because
58 records already put `pos` past 1080 and the split fires first, so a 256-user
reply is not reachable through this route. Beside the cases the run records
`name_arrays`, fourteen rows of `Utils.StringToBytes` including a lone high
surrogate that throws `IndexOutOfRangeException`, and `bytes_to_string`, thirteen
rows of the inbound `Utils.BytesToString` at `LLClientView.cs` 9535 over the
`Data.Name` field shapes a viewer can put in one. The two tables' OpenMetaverse
line numbers are `OpenMetaverse.Types/UtilsConversions.cs` at the
`libopenmetaverse` revision [REFERENCES.md](../../docs/REFERENCES.md) records for
the build Tranquillity ships — that file is not in the pin, and as the note under
"Commands" says the package's behaviour is read by running it; `overloads` names
every public static signature the package declares under either name, sorted,
because it also carries a bounded two-argument `StringToBytes` the picker does not
call and a citation has to say which one it means.

Q953 added one top-level key to the same run, `search`, which records the other
half of the door: the handler itself rather than the reply it sends. Its fifteen keys
are `handler`, `lookup`, `hypergrid_override`, `gate`, `subscription`, `cache`,
`expiry_constants`, `stamps`, `request_bodies`, `passes`, `probe`, `culture`,
`gate_rows`, `cases` and `purge`. Thirty cases
give `UserManagementModule.HandleAvatarPickerRequest` (240-247) an account
service and a name cache and record the lookup `GetUserData(query, 500, 1)`
(276-323) makes and the reply or the silence it produces — the account pass, the
cache pass and `HGUserManagementModule.AddAdditionalUsers` (64-155) in that order,
behind the five shapes the `[Modules]` section can take, including the TB427 row
where `Initialise` throws before it can decide anything. Each case carries the
`scope_id` its lookups were posted under, nil on the two that never reach a handler,
and an `expired_stamps` list which is `[]`
on twenty-nine of the thirty and holds one row on the case whose entry is a
millisecond behind the clock when the search reads it. The cache pass's
`ToLower` and one-argument `StartsWith` are recorded under `culture`, whose nine keys
are `installed_by`, `culture`, `default_thread_current`, `lcid`,
`expression_at_310_and_317`, `pairs`, `ignorable`, `mark` and `boundary`:
**twenty-five** pairs measured with the pin's own two culture setters installed
against six comparisons, and three measurements of the runtime's own collation data
beside them — the 962 code points in 88 ranges `ignorable` holds, the **678 code
points in 163 ranges** `mark` holds and the **956-row** `boundary` corpus. That is
what settles the rule a Rust port has to reproduce, and what leaves one row — U+0130
under a plain `i` — as a divergence in the lower-casing rather than in the
comparison. `purge` witnesses the sweep on two caches built at the 500 ms floor:
one without waiting, so the reflective `Purge` is the only sweep in it, and one
waiting for `Values` to drop rather than for a schedule, because `Add`'s clamp at
184 makes the smallest positive deadline the cache's whole interval and `CheckTimer`
(65-68) arms a one-shot timer at that same interval, so a fixed sleep lands on the
deadline itself and goes either way. Four cases reach another grid through an
`HttpListener` stub on one of three fixed ports, `38081` to `38083`, answering with
a UUID, with a fault, or not at all; the ports are fixed rather than chosen because
the fixture is compared whole and cannot carry a moving address, and a host that
holds one of them fails the run naming the constant to change.

As with `botprofile`, `verify` is not a mode: the recording carries no database and
no server, so a fresh run is compared against the committed file as a whole. Thirty
runs of the command above all produced 362651 bytes, all thirty exited 0 and wrote
nothing to stderr, and all thirty are the file they were compared against once the
four stamp names are masked — 6029 compared fields, 91 masked, none differing in any
of them. Those thirty measured the file as it stood before `mark` and `boundary`
joined `search.culture` and before its pairs grew from seventeen to twenty-five; the
file the repository carries now is **477755 bytes** over 14,104 lines and its
SHA-256 is `64ec2fea64f1aa4a038239c519e062da436e3bbfc45f10addf1345845cf1d853`. The
compare masks four field names and nothing else — `stamp_ms`, `stamp_after_add`,
`stamp_written` and `now_ms` — because each is a deadline on a cache's own clock.
How many of them actually move was measured rather than assumed: over those thirty
runs at this pin **one path in the whole file moved**, `cases[21]/cache_after/1/stamp_ms`,
it moved in all thirty, and it moved inside a band of 28 ms — 3600034 to 3600062,
the file's own figure inside it then at 3600038 and now at **3600036** — so
the mask is wider than the one path needs and holds on a slower host. The file those
thirty were compared against is therefore not byte-identical to any of them, and
that one figure was the only thing that differs. `search`'s own `stamps` and
`request_bodies` prose says which and why, and the Rust side reads ids and
the two booleans in `expired_stamps` and not those figures.

The file the repository carries now has a measure of its own, and it is the stronger
of the two: **six runs** of the command above at Pin10 with the reference clone clean
-- `git status --porcelain` empty and `rev-parse HEAD`
`7dbaf74dd6d4c520d31875b7e37a31fade29323a` -- the build exit 0 with no warning and
no error, all six exit 0 with an empty stderr, and all six **477755 bytes and
byte-identical to the committed file and to each other**, each compared whole against
it at **9425 compared fields, 91 masked, none only in one side and none differing in
any of them**. Two of the six were under `LANG=en_US.utf8` and four with no locale
variable, so the locale property above now holds on a file that carries three
host-derived fields and not only the top-level `runtime`. And where the earlier thirty
differed from their file by one figure, these six differ from theirs by nothing: the
one path that moved over the thirty did not move over these six, so this file is one
of its own runs and that file was not. The mask had nothing to mask.

**Eleven of those thirty runs were made under `LANG=en_US.utf8` and nineteen with no
locale variable set at all, and the file came out the same either way.** A fixture
compared whole cannot carry a field the host decides, so `CultureRow` writes the
pin's own values where there are any: `culture`, `default_thread_current` and
`lcid`, which `Culture.SetCurrentCulture()` and `SetDefaultCurrentCulture()`
install, and the literals beside them. `ignorable`, `mark` and `boundary` are the
three exceptions and the code says so of each: `IgnorableRow`, `MarkRow` (3095) and
`BoundaryRow` (3205) each ask this runtime's own collation data a question, the
first two of every code point in U+0000..U+10FFFF and the third of a corpus built
out of twelve atoms, so a host with a different ICU build writes different ranges,
different counts and different answers and fails the compare, and what that means is
a re-measurement of `IGNORABLE` and `MARK` in
`crates/ferroan-client/src/name_prefix.rs` and not a defect in the
recording. `pairs` is the same data over twenty-five fixed pairs and `boundary` over
956 fixed rows, and both move the same way, but only if one of those answers flips.
Three fields it used to write are gone — `culture_before`
and `default_thread_current_before`, which read the two setters' *predecessor* and
so carry the host's locale, measured here as `""` in one environment and `en-US`
in another, five bytes of a file the mask does not cover; and `installed_cultures`,
which is `CultureInfo.GetCultures(CultureTypes.AllCultures).Length`, a count over
the runtime's own ICU data that nothing in the pin produces. The one field left in
the file that names the machine is the top-level `runtime`, and
[docs/testing/oracles/avatar-picker-packets.md](../../docs/testing/oracles/avatar-picker-packets.md)
states what is and is not host-derived. The `pin`
field is measured rather than written down: the project binds the reference root
it compiled against into the assembly as `FerroanRef` metadata, and
`PickerCases.MeasuredPin` reads it back, runs `git rev-parse HEAD` on that
checkout, requires it to equal the revision [REFERENCES.md](../../docs/REFERENCES.md)
lists for the `OpenSim-Tranquillity` row through `ReferencePins.Revision` and
requires `git status --porcelain` to be empty, so a pin move, a dirty checkout or
a build against the wrong revision fails the run rather than record a revision it
did not run against. The root is deliberately not compared against `FERROAN_REF`:
the build command above points `FerroanRef` at the task clone while the variable
names the shared checkout the clone was made from. What the recording does not
witness — the sequence number, the zero coding, the socket, and the other world's
own answer, which is the stub's and not an agent service's — is in
[docs/testing/oracles/avatar-picker-packets.md](../../docs/testing/oracles/avatar-picker-packets.md).

```sh
# The one packet the pinned sender writes for the asker's own (399) (Q921).
dotnet .../ProfilesOracle.dll userinfo > fixtures/profiles/userinfo.json
```

`userinfo` takes no arguments and writes one object to stdout
(`UserInfoCases.cs`). It is the second of the two modes that measures a *packet*
and the cheaper of them, because `SendUserInfoReply` (`LLClientView.cs`
4453-4468) is a public instance method that reads two things off the client and
nothing else — `m_agentId` at 4457 and `m_udpServer`, which `OutPacket` (12895)
reaches — so unlike `botprofile` it needs no scene, no presence graph, no module
and no database: an `LLClientView` made without its constructor, with those two
fields set and read back, is the whole harness. The capture overrides
`SendPacket` (687-709) as before, so the two forms are again the probe's own
serialisation of the collected packet and not one the final send reported.

Eleven cases are the three arguments the two callers pass — `HandleUserInfoRequest`'s
`else` (9552) gives `(false, true, "")` and `UserProfileModule.UserPreferencesRequest`
(1532) gives the three the service answered — over an empty email, an ASCII one, one
wider than one byte a code unit, three carrying a U+0000 (inside, leading,
trailing), a 300-unit one and one of 70000 units, past the `Variable 2` width
`message_template.msg` 8641 gives the field. Beside them fifteen rows measure
`Utils.StringToBytes` on its own, so the rule the email rows show is the rule and
not an artefact of the encoder. All eleven send, none throws, and none is
zero-coded — `UserInfoReply` is `Unencoded` at 8632 — though the recorded `zero_len`
is shorter than the plain `plain_len` on every one, which is why both are carried.

No step carries a wall clock, so a fresh run is a whole-file compare;
`fixtures/profiles/userinfo.json` was re-run byte-identical after
`UserInfoCases.cs` joined the project. Two rows are cut rather than recorded whole:
a text and an email past 4096 bytes carry their first and last thirty-two bytes and
their length, because the one thing the 70000-unit row witnesses is that the pin
allocates the whole array and writes a count that cannot hold it.

## What the capture decides

The connector registers eighteen names and the handlers read the request map
by reflection over the C# field names, so the fixture is the only record of
which name is which, which key a field carries and which values the serializer
drops. Three points it settles that no reading of the source can:

- `HandleJsonRpcRequests` copies `id` out of the request before it tests
  `jsonrpc`, so a reply opens `{"id":...,"jsonrpc":"2.0",...}`.
- `SerializeJsonString` leaves out a member whose value is false, 0, the empty
  string, the zero UUID or the undef, which is why a default model answers
  `{}` and a written pick loses `TopPick` on SQLite.
- `BaseHttpServer` compares the raw `Content-Type` header against
  `application/json-rpc` exactly, so a charset suffix and `application/json`
  are both a 404. The two cases are in the fixture.

## Driving it from cargo

`cargo xtask profiles cross sqlite` builds this project through
[`xtask/src/asset_oracle.rs`](../../xtask/src/asset_oracle.rs), sets
`FERROAN_PROFILES_ORACLE` to the built DLL and `FERROAN_PROFILES_CROSS=1`, and
runs `profiles_sqlite_cross_read` in `ferroan-services`.
`cargo xtask profiles cross postgres` does the same with
`FERROAN_PROFILES_POSTGRES_CROSS=1`, and also sets `FERROAN_POSTGRES_URL` for
the Rust store's own pool and `FERROAN_PROFILES_ADO_POSTGRES` for the plugin's,
both pointing at the schema-server container's `ferroan` database; it runs
`profiles_pgsql_cross_read`. A second test,
`the_profiles_list_bounds_refuse_instead_of_truncating`, needs no oracle: it
drives both list bounds from both sides and asserts the refusal and the limit id
`ferroan-diag` reports.

The cross-read writes the six tables through the pinned plugin and through
`crates/ferroan-services/src/profiles`, dumps both databases with `dump`, and
compares every cell; then it reads each database with the other side and
compares every field. The test says so and passes when the two environment
variables are unset, as the other stores' cross-reads do. With the gate set it does
not skip: the task builds the oracle before it runs cargo and reads a zero exit as
the cross-read having run, so an oracle path that is unset, empty or not a file
fails the test rather than reporting a read that never happened.

`cargo xtask profiles cross mysql` does the same against the pinned
`MySQLUserProfilesData` on the shared MySQL server the other database
cross-reads use: the task builds this project, sets `FERROAN_PROFILES_ORACLE`,
`FERROAN_PROFILES_MYSQL_CROSS=1`, `FERROAN_MYSQL_URL` and
`FERROAN_PROFILES_ADO_MYSQL`, and runs the `profiles_mysql` filter, which
matches both `profiles_mysql_cross_read` and
`profiles_mysql_list_bounds_refuse_instead_of_truncating` — the second needs
the server but no oracle and seeds 4,097 rows for the row bound and 3,604 rows
at 255-character names for the byte bound. The connection string the task sets
carries no `Old Guids` key and the cross-read refuses one that does: the run
measures the connector's default Guid mode, which is the mode the pin's own
reads run in. Both tests hold the profiles module's bounds mutex the SQLite
bounds tests share, because the `ferroan-diag` refuse counters are
process-global. `docs/found/Q34b.md` records what the phases compare.

`cargo xtask profiles cross postgres` does the same two-direction comparison
against the pinned `PGSQLUserProfilesData` on the PostgreSQL 16 schema-server
container; [docs/found/Q34c.md](../../docs/found/Q34c.md) records what the
phases compare.

`cargo xtask profiles service-verify` (Q34e) builds this and compares the Rust
service with a fresh capture: it records `service generate` under `.scratch/`,
replays the fresh recording through
`crates/ferroan-services/tests/profiles_service.rs`, and compares it with the
committed fixture with the wall-clock stamps normalised — the oracle's own
`verify` mode cannot pass the committed file, because the classifieds writes
stamp the day each step was recorded. See
[docs/found/Q34e.md](../../docs/found/Q34e.md).

The `service-mysql` and `service-postgres` modes are called by
`cargo xtask profiles service-verify mysql|postgres` (Q34f): each run creates a
dedicated database on the schema-server container, records
`service-mysql`/`service-postgres generate` into it, replays the fresh
recording through `crates/ferroan-services/tests/profiles_service.rs` —
single-threaded, because every server-backed test shares the one database and
empties the six tables as it opens its store — and compares the fresh capture
with the committed `fixtures/profiles/service-mysql.json` and
`service-postgres.json` by the same masked-stamp compare, a span difference
allowed within the two runs' recorded write intervals on the MySQL leg alone —
its upsert leaves `creationdate` at the row's first write, so an echo of a
twice-written row carries the seconds between the two writes — while
PostgreSQL's UPDATE arm names both columns
(`PGSQLUserProfilesData.cs` 136-138) and its spans compare exactly, as the
SQLite capture's do (`SQLiteUserProfilesData.cs` 126, 129-130). The two backends'
captures differ from the SQLite one where the plugins do: the classifieds
upserts differ — PostgreSQL's, with no `WHERE` on its UPDATE, re-keys the row
it finds — the classified delete answers success where SQLite's mistyped
`:ClasifiedId` placeholder refuses, and the app-data and preference operations
answer their own backend's error texts.
[docs/found/Q34f.md](../../docs/found/Q34f.md) records the round.
