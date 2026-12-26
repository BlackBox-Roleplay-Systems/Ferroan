# groups-oracle

One program, six shapes. The store shape is one `IGroupsData` call per
process against the pinned `SQLiteGroupsData`, `MySQLGroupsData` or
`PGSQLGroupsData` plugin, so `cargo xtask groups cross sqlite`,
`cargo xtask groups cross mysql` and `cargo xtask groups cross postgres` can
compare the Rust groups stores with the C# stores in both directions over the
eight `os_groups_*` tables. Four HTTP shapes drive a real handler over a
loopback `BaseHttpServer`, always over the SQLite plugin; three of them drive
`GroupsServicePostHandler` — `service` records the nine `POST /groups` reads and the eleven writes into
`fixtures/groups/service.json`, `notices` records the change-notice observations
in `fixtures/groups/change-notices.json`, and `memberships` records the three
`GETMEMBERSHIP` bodies in `fixtures/group-memberships` — and the fourth,
`hg-groups` (Q37f1), drives the hypergrid `HGGroupsServicePostHandler` and, in
its second half, the `GroupsServiceHGConnector` that calls a grid like it.
`cargo xtask groups service-generate` and `service-verify` run all four HTTP shapes. The sixth, `membership`, records the three seed agents' active-membership answers (Q745) and, beside each, the row list one `ActivateGroup` (368) sends the viewer as 389 (Q758), and `cargo xtask groups membership-generate` and `membership-verify` run it.

The `service` shape's cases are not only the nine reads' hits and misses: ten of
them pin OpenMetaverse's `UUID(string)` constructor, whose acceptance is wider
than the `UUID.TryParse` the store's columns use, because the connector builds
every request id with `new UUID` and the constructor reads a leading id out of a
longer text. Six send an id with a tail, one sends a leading tab the
constructor refuses, and three repeat the rule on three more handlers; each
recorded reply is compared with the step that sends the clean id, so a mirror
that accepted any text containing an id would match the six and not the seventh.
`fixtures/groups/README.md` lists them.
Two more of them pin `GroupPowers.GroupBanAccess` from both sides: the
seed's `Bans` role carries exactly bit 51 and its holder, who is not the
owners role, is answered the ban list, while a member who holds only
Everyone is refused, so a mirror whose bit is any other answers one of the
two steps differently.

The write shape (Q33e) records the eleven write handlers' steps: each step's
reply, and for 133 of them a dump of the eight tables the step left, every
column cast to text. `CreateGroup` draws random ids and every stamp is the
wall clock, so the dump and the recorded replies carry placeholders both sides
substitute from their own run — the created group's three ids, discovered from
the reply and one database query, and stamps inside a 300-second margin of the
run's clock — and the rows are sorted after substitution with an ordinal
compare, so the dump compares exact about what the pin guarantees. One read the
pin does not fix, `RetrieveRoles`' order over a created group's roles, is not
recorded at all; [docs/found/Q33e.md](../../docs/found/Q33e.md) carries the
measurement and the design.

The `notices` shape (Q33f) records four kinds of step in one document. Nineteen
`POST /groups` steps — one body per method the tell branch names, the exclusions
(`INVITE`, a read), the three `GroupID` shapes the branch refuses, and the two
key-gate 403s — each carrying its reply and the group and avatar it told a
recorder standing where the connector's notifier goes (`GroupsServiceRobustConnector.cs`
79's four-argument handler, the same one the connector builds). Eight
`POST /groups-changed` steps the pinned `GroupsChangedHandler` answers, read
through a real `RemoteConnectorCacheWrapper` whose fetch counter is the
evidence that a notice the handler took forgets what was cached and that a
refusal reads nothing; the expectation beside them is the pin's own
`GroupsChangeNotice.Groups`/`Agents` parse, not the handler's answer. Seven
`GroupsChangeNotifier` steps through the constructor's test seams
(`GroupsChangeNotice.cs` 207-215, "replaced in tests") with fixed ids, each
pinning one behaviour of the pin's own `GroupsChangeNoticeTests.cs`. The
gathered bodies are recorded in sorted order, because the pin's pending
dictionaries are unordered (201-202) and its own tests compare sorted sets
(`GroupsChangeNoticeTests.cs` 170): the oracle writes each post's body through
the pin's own readers and `Body` builder with both fields' values sorted, so
generate and verify build the same canonical form and a fresh run's
enumeration cannot fail the gate. And one
wire capture: the real `Post` (279-284) against a raw loopback stub, so the
recorded request is the bytes `WebUtil.MakeRequest` (`WebUtil.cs` 1227-1315)
puts on the wire. Both handlers share one `BaseHttpServer`, whose
longest-prefix routing keeps `/groups` and `/groups-changed` apart.

The `hg-groups` shape (Q37f1) is two halves in one document, run one after the
other on the one port. The `steps` half drives the real `HGGroupsService` over
the real `HGGroupsServicePostHandler` and the real `ControlPlaneAccess`
(`HgGroupsCases.cs` 502 — a loopback recording can only reach the marker-header
refusal, since `IsTrustedAddress` accepts loopback before it looks at the
configured hosts), over `fixtures/groups/hg-seed.json`, which the same
`GroupsServiceCases.WriteSeed` the Q33 shapes use writes through `IGroupsData`
and `IGridUserData`. The `forms` half drives the real `GroupsServiceHGConnector`
against a recording stub on that same port once the first server has stopped, so
what is recorded is the bytes the connector puts on the wire, the reply the stub
answered with and the answer the call read back out of it; the replies are the
ones the first half recorded, so the parse is pinned against bytes the pin's own
service wrote. Two writes leave rows no handler reads back, so each records them
beside the reply, and the three placeholders both sides substitute — `<invite>`
for the random `InviteID` on both sides of the witness, `<stamp>` for a stamp
cell that is this run's own clock, which reaches it two ways: the invite row's
`CURRENT_TIMESTAMP` `timestamp` column, which the ADO driver renders per host,
and a notice row's `TMStamp`, an `int` column holding the seconds the service
wrote — and `<remote-port>` for the ephemeral port the recorded request carries
— are what let the two runs agree. It takes `hg-groups <generate|verify> <pin> <port>
<fixture>`, reads the seed from `hg-seed.json` beside the fixture, and needs no
environment variable beyond the two the other HTTP shapes treat as optional.
The description is [docs/testing/oracles/hg-groups-service.md](../../docs/testing/oracles/hg-groups-service.md).

The `membership` mode is the tool's sixth shape (Q745). It records what the
pinned code answers for the three seed agents of
`fixtures/group-memberships/seed.sql` — Local through
`GroupsService.GetAgentActiveMembership`, and Remote through
`GroupsServiceRemoteConnector` posting the real `GETMEMBERSHIP` form through
a recording handler to the same `GroupsServicePostHandler` Robust would run,
on two loopback ports — and writes or checks
`fixtures/group-memberships/active-membership.json`. It takes
`membership <generate|verify> <pin> <fixture.json>`, requires
`FERROAN_GROUPS_ADO` and `FERROAN_GROUPS_MEMBERSHIP_SEED` (the `seed.sql`
path), never reads stdin, and starts the two loopback servers; nothing
leaves the machine. `cargo xtask groups membership-generate` and
`cargo xtask groups membership-verify` run it. `StorageProvider` is set to
the absolute path of the loaded `OpenSim.Data.SQLite.dll`, because
`ServerUtils.LoadPlugin` resolves the provider as a path and the oracle's
per-project artifacts layout does not put the dll beside the executable; the
same dll serves both plugins `GroupsServiceBase` loads, as it does on a real
grid.

Q758 adds the row list beside each single membership: the rows one `ActivateGroup` (368) sends the viewer, the 389 being the packet they leave as on the path a region with no event queue takes. Locally that is the local connector's pass-through (`GroupsServiceLocalConnectorModule.cs` 298-301) to `GroupsService.GetAgentGroupMemberships` (817-843), whose four statements carry no `ORDER BY` and whose `RequestingAgentID` it never reads; remotely it is the remote module's reach to `GroupsServiceRemoteConnector.GetMemberships` (`GroupsServiceRemoteConnectorModule.cs` 247-253), which posts `AgentID`, `ALL=true` and `RequestingAgentID` and appends `METHOD` last (`MakeRequest` 709-727), and reads back the `m-0`, `m-1`, … list `HandleGetMembership`'s all-branch answers (`GroupsServiceRobustConnector.cs` 421-437). Each arm records every one of the eighteen fields `MembershipRecord` (`crates/ferroan-services/src/groups/service.rs` 139-158) carries, in `GroupMembershipKey`'s order (`xtask/src/owner_lookups.rs` 587-606) and no other: the three numbers as the decimal text the pin's own writer puts on the wire, because `GroupPowers` reaches `u64::MAX` in the owner's row and a JSON number is not exact for it, the seven flags as JSON booleans, and the four texts through the pin's `Sanitize` (`GroupsExtendedData.cs` 103-106), so a null and an empty text are one recorded value. `AccessToken` is the one field the base type does not carry — it is declared on `ExtendedGroupMembershipData` (48-51), which both arms do build — so it is read through a pattern match. The rows are sorted into a canonical order before they are written, the way the `notices` shape sorts its gathered bodies (`ChangeNoticeCases.cs` 759-779): field by field in that same order, each with its own type's natural order. The pin fixes no order, `fixtures/groups/README.md` records the same of `RetrieveRoles` — "its order flipped in about one run in ten" — and the `alike_lists` doc in `xtask/src/owner_lookups.rs` compares after a sort for that reason, so a fixture whose row order can flip would fail `membership-verify` at random. The Rust reader sorts its own side with the same key before it compares, and one test witnesses the committed lists are already in that order.

The project references the pin's `OpenSim.Data`, `OpenSim.Data.SQLite`,
`OpenSim.Data.MySQL`, `OpenSim.Data.PGSQL`, `OpenSim.Addons.Groups` and
`OpenSim.Framework.Servers.HttpServer` through `FerroanRef` (`FERROAN_REF`,
default `~/Git/reference`); nothing is copied into this repository. The task
clone needs full history: on a shallow clone the build fails in
Nerdbank.GitVersioning, which cannot compute the version height without commit
`aaa519076af32f7de77e8ca2b61df0802e4ab24a`, and its height walk reads
historical `version.json` blobs through its own git reader, which does not ask
Git to fetch a missing one. Deepen `.scratch/oracle-sources/OpenSim-Tranquillity`
and fetch those blobs before building, as `docs/TESTING.md` describes for CI.

The connection strings stay in the environment. `FERROAN_GROUPS_ADO` is
required by the store shape and optional for the four HTTP shapes, which each
make a temporary copy of the committed `os_groups_Store.db` and
`GridUserStore.db` so neither fixture is seeded in place;
`FERROAN_GROUPS_GRIDUSER_ADO` overrides the second. Each shape removes the
copies it made when it returns or throws, as the estate and Experience oracles
do, so a run whose comparison fails leaves nothing in `$TMPDIR` either; an
override names no file to remove. `FERROAN_GROUPS_BACKEND` selects the plugin
the store shape drives, `sqlite` (the default), `mysql` or `postgres`; any other value
is a configuration mistake and exits 2, and the four HTTP shapes never read it.
`FERROAN_GROUPS_REALM` defaults to `os_groups` and
`FERROAN_GROUPS_GRIDUSER_REALM` to `GridUser`, the
`[Groups] Realm` and `[GridUserService] Realm` defaults. In the store shape
stdin is one JSON object (at most 1 MiB) and stdout one JSON object; a failure
prints a scrubbed message and exits 1.

The plugin's constructor runs the `os_groups_Store` migration, which is a
no-op on a database the schema tool already migrated. The `migrate`
operation is that constructor and nothing else. The SQLite cross-read always
hands it the
`fixtures/db/sqlite/os_groups_Store.db` copy after the Rust side has written
to it, and closes its pool first; the MySQL cross-read hands it a throwaway
`mysql:8.4` container of its own, on a port nothing else holds, loaded from
`fixtures/db/mysql/schema.sql` through the container's own client and still
handed the `migrate` operation, which is then the no-op that proves the
constructor accepts the loaded schema; the
PostgreSQL cross-read hands it a database loaded from
`fixtures/db/postgres/schema.sql` — which the Q33f replays the two cross tasks
run after the cross-read need in full, `GridUserStore` at version 2 among it —
or left empty
for the constructor to migrate, which serves the cross-read alone. The `memberships` shape reads that table's
`migrations` row before and after applying `fixtures/group-memberships/seed.sql`,
and both must say version 2.

`GroupsService` is built through its two-argument constructor, the one the pin's
own store tests use: the one-argument one starts a 24 hour cleanup timer. Its
`StorageProvider` is the built plugin's own assembly path, because the pin's
plugin loader looks for the file beside the running assembly. The `service`
shape's handler takes no `IServiceAuth` and no `SecretKey`, so its fixture
records no 403 and no notices; the `notices` shape's is the four-argument
handler the connector builds with the key and a notifier
(`GroupsServiceRobustConnector.cs` 79), and its fixture records the gate's two
403s and the tell branch's eleven notices. The `hg-groups` shape's is neither of
those two: it is `HGGroupsServicePostHandler` built the way
`HGGroupsServiceRobustConnector.cs` 94 builds it, with a real `ControlPlaneAccess`
over the same config, so its fixture records the gate's two marker-header 403s
and the empty body each leaves behind. Ferroan implements the gate and the
tell branch as of Q33f (see `crates/ferroan-services/README.md`).

Each operation names the `IGroupsData` method it drives (`SQLiteGroupsData.cs`,
`MySQLGroupsData.cs` or `PGSQLGroupsData.cs` at the pin);
`retrieve-principal-group-membership` and
`retrieve-principal-group-memberships` answer null, as all three plugins do.
This tool is not part of `cargo xtask check`; the cross-reads run it through
`cargo xtask groups cross sqlite`, `cargo xtask groups cross mysql` and
`cargo xtask groups cross postgres`, the four HTTP shapes through
`cargo xtask groups service-generate` and `service-verify`, and the membership
recording through `cargo xtask groups membership-generate`
and `cargo xtask groups membership-verify`, all of which need the .NET SDK.
