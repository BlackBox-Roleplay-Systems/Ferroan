Q694d's remote-admin update user follows Tranquillity
`Source/OpenSim.ApplicationPlugins.RemoteController/RemoteAdminPlugin.cs`
(`XmlRpcUpdateUserAccountMethod` 1345–1459, the `ChangeUserPassword` helper behind
its password step 2637–2663, and the one name `admin_update_user` 147 registered to
the method) at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a` (BSD-3-Clause,
copyright OpenSimulator contributors).
`crates/ferroan-region/src/update_user.rs` is a new file derived from the pin and
retains that notice with those paths and that revision; the paths it names beside
the plugin include `Source/OpenSim.Region.Framework/Scenes/Scene.cs`, whose four
service getters the file's comments cite for the two that throw where no module
registered (636–670) and the two that answer null (713 and 731), and
`Source/OpenSim.Framework/Util.cs` for `RegionToWorldLoc` (450–453), the
`regionCoord << 8` the position lookup shifts by; and, for the two caches the
connectors the shipped configuration selects hold,
`Source/OpenSim.Region.CoreModules/ServiceConnectorsOut/UserAccounts/RemoteUserAccountServiceConnector.cs`
(the by-name override 145–158, over the base
`Source/OpenSim.Services.Connectors/UserAccounts/UserAccountServicesConnector.cs`
89–102),
`Source/OpenSim.Region.CoreModules/ServiceConnectorsOut/UserAccounts/UserAccountCache.cs`
(the name-keyed store at 86 and 91, read under the same `ToLowerInvariant` at
116, and the three expiries at 37–39),
`Source/OpenSim.Region.CoreModules/ServiceConnectorsOut/Grid/RegionGridServiceConnector.cs`
(`AddRegion` 144–157 caching the running scene and the cache read at 262–265 that
precedes every remote call) and
`Source/OpenSim.Region.CoreModules/ServiceConnectorsOut/Grid/RegionInfoCache.cs`
(`HANDLEMASK` and `HANDLECOORDMASK` 42–43, the local entry at 121 and 164–167,
`TryGet` at 422–424 and the scope-dropping `Get` at 345–349).
`Source/OpenSim.Server.RegionServer/AppData/config-include/Grid.ini` 19 is what
names the account connector those first two files hold, and 16 the authentication
one; neither file's text is ported, only the behaviour its lines witness.
`RemoteAdminPlugin.cs` joins the
source the entries
[q688-remote-admin-listener.md](q688-remote-admin-listener.md),
[q689-remote-admin-create-region.md](q689-remote-admin-create-region.md),
[q690-remote-admin-region-lifecycle.md](q690-remote-admin-region-lifecycle.md),
[q692-remote-admin-shutdown-and-restart.md](q692-remote-admin-shutdown-and-restart.md),
[q693-remote-admin-agents-and-teleport.md](q693-remote-admin-agents-and-teleport.md),
[q694a-remote-admin-exists-user.md](q694a-remote-admin-exists-user.md) and
[q694c-remote-admin-create-user.md](q694c-remote-admin-create-user.md) already
carry for the listener and its method bodies. This row adds the update body into
the listener's dispatch and records it in its own crate entry
[remote-admin.md](../crates/ferroan-region/entries/remote-admin.md) rather than by
editing an earlier row's entry or the shared [NOTICE.md](../NOTICE.md) list, which
[docs/PORTING.md](../docs/PORTING.md) 69 forbids; the crate entry rests on
[D-Q790](../docs/decisions/D-Q790-docs-one-file-per-entry.md) and
[D-Q797](../docs/decisions/D-Q797-architecture-testing-and-oracle-entry-files.md),
which leave `ARCHITECTURE.md`'s generated table to `cargo xtask fold-entries`.

The interfaces the header names beside the plugin, and
`Source/OpenSim.Framework/Util.cs`, are read at the same revision for the
behaviour the body reproduces and port little of their text:
`Source/OpenSim.Services.Interfaces/IUserAccountService.cs` (the by-name lookup's
contract 203–205, and the account the reply's `avatar_uuid` carries), which joins
the entries
[q689-remote-admin-create-region.md](q689-remote-admin-create-region.md),
[q813a-user-account-service-oracle.md](q813a-user-account-service-oracle.md),
[q694a-remote-admin-exists-user.md](q694a-remote-admin-exists-user.md) and
[q694c-remote-admin-create-user.md](q694c-remote-admin-create-user.md) already
carry; `Source/OpenSim.Services.Interfaces/IGridService.cs` (`GridRegion`'s
`RegionID`, the row the position lookup answers);
`Source/OpenSim.Services.Interfaces/IGridUserService.cs` (`SetHome`'s four
arguments 125 and the `GridUserInfo` row), which joins
[q482c-server-initiated-teleport.md](q482c-server-initiated-teleport.md) and
[q694a-remote-admin-exists-user.md](q694a-remote-admin-exists-user.md); and
`Source/OpenSim.Services.Interfaces/IAuthenticationService.cs` (`SetPassword`),
which joins [q36b-crates-ferroan-services.md](q36b-crates-ferroan-services.md) and
[q694b-region-authentication-client.md](q694b-region-authentication-client.md). The
parameter checks and the two conversions the body runs — `check_strings`,
`convert_to_u32`, `member`, `cast_string` and `NULL_REFERENCE` — are
`create_region.rs`'s, widened to `pub(crate)` by Q694c and carrying the same
recorded texts; none is widened further for this row.

The four client calls the body makes port from connectors already in the notices
and are region clients it reads rather than copies:
`Source/OpenSim.Services.Connectors/UserAccounts/UserAccountServicesConnector.cs`
(the by-name lookup 89–102 posting `ScopeID`, `FirstName` and `LastName`, and its
catch answering a failed call a null 364–400) becomes
`crates/ferroan-region/src/grid.rs`'s `account_principal_by_name`, which this row
reaches **twice as interface calls and once on the wire** where the accounts service
answers the name the request asked for, as all 23 recorded rows do: the second, at
`UUID.Zero` as 2643 does, is then answered from the shipped connector's name cache
(RemoteUserAccountServiceConnector.cs 149–151) and posts nothing, the cache being
keyed on the account's invariant-mapped **reply** name and on neither the scope nor
the principal id, so an answer spelling the pair differently keys the entry out of
reach of that second read and costs it a post rather than a hit;
`Source/OpenSim.Services.Connectors/Grid/GridServicesConnector.cs`
(`GetRegionByPosition` 257–290, answering the connector's null from the catch at
285–289) becomes grid.rs's `region_id_by_position`; and
`Source/OpenSim.Services.Connectors/GridUser/GridUserServicesConnector.cs`
(`SetHome` 128–137 over the `Set` behind it 165–205, whose catch answers a
transport failure a `false` at 199–204) becomes grid.rs's `set_home`. Each joins
the entries [crates-ferroan-region-ports.md](crates-ferroan-region-ports.md),
[q694a-remote-admin-exists-user.md](q694a-remote-admin-exists-user.md),
[q658b-tools-set-home-oracle.md](q658b-tools-set-home-oracle.md) and
[q725-estate-connector.md](q725-estate-connector.md) already carry. The
authentication the password step reaches is
[q694b-region-authentication-client.md](q694b-region-authentication-client.md)'s
and is read, not ported:
`Source/OpenSim.Services.Connectors/Authentication/AuthenticationServicesConnector.cs`
`SetPassword` 155–159 answers the connector's own false without posting.

`crates/ferroan-region` gains the one new module `update_user.rs` and one dispatch
arm; it adds no client, no configuration key and no new dependency. The one new
bound is the account name cache the connector `Grid.ini` 19 ships keeps across
requests, which
[remote-admin.account-cache-entries](../docs/limits/remote-admin.account-cache-entries.md)
records at 4096 entries and reports through `drop_bound`. The outgoing service
calls carry the pin's own 30 s transport deadline
(`crates/ferroan-region/src/grid.rs` 570 and 799, over `WebUtil.cs` 297, which
the connector's own post at `UserAccountServicesConnector.cs` 150–153 reaches
with no timeout argument), and no limit id carries it: an overrun is an error the
body answers where the pin's catch answers one, and not a drop the diagnostics
reports. The request's own size stays under
[remote-admin.request-body](../docs/limits/remote-admin.request-body.md). The
password the update sets is in two kinds of cell in the
fixture and in no others: the recorded `request`, which it has to be because the
replay posts that body, and the recorded `SetPassword` service-call line, which
carries the principal 2643's lookup returned and the password 2648 hands over. No
log line, error text or socket carries it. The pin's own two lines in
`ChangeUserPassword` name the account and not the password (2652–2653, 2660), and
neither does Ferroan: `set_password` opens no socket, the pin's connector
(`AuthenticationServicesConnector.cs` 155–159) answering a bare false under
"nope, we don't do this". The recording is new Ferroan code under the
same [D13](../docs/DECISIONS.md) exception the listener entry records and copies no
C# source: `tools/remote-admin-oracle` builds the pinned plugin's
`XmlRpcUpdateUserAccountMethod` against a real pinned `Scene` whose grid user
service is a recording stub, whose account service is the connector `Grid.ini` 19
ships standing over a loopback accounts server, and whose grid and authentication
services are dispatch proxies, writes the twenty-three cases of
[fixtures/remote-admin/update-user.json](../fixtures/remote-admin/update-user.json),
and [crates/ferroan-region/tests/update_user.rs](../crates/ferroan-region/tests/update_user.rs)
replays each through `RemoteAdmin::handle` against the recorded reply bytes, the
members read back off the pin's hashtable, the posted form fields, the number of
forms the accounts stub received, the `SetPassword` arguments and the log lines,
and drives one case from a real HTTP POST through the axum router the region
mounts. `crates/ferroan-region/src/main.rs` then runs the production mount
itself: a configured region, the three builders `stage_listeners` calls over it,
the listener `bind_policy` chooses for that configuration bound and served, and
the recording's local-home and refused-home cases posted to the bound address, then
the pair the name cache's key turns on — `Νίκος Avatar` cached against
`ΝΊΚΟΣ Avatar` asked, and an exact repeat of the first.
Nothing in the fixture is generated — the body mints no principal, so the account's
is seeded and the file carries no placeholder and no substitution — it carries no
stack trace, and the two `UpdateUserAppearance` lines Q695 (P5.76c) owns are cut and
counted rather than trusted. The divergences the port carries —
`UpdateUserAppearance` 1442 left to Q695, the un-taken request lock, the two
discarded answers, the warning with no home fallback, the two password steps'
disagreement about a null authentication service, `RegionInfoCache.addToInner`
502–527 not carried, and the name cache serving this body's two by-name reads
only, where the pin's connector serves every by-name read — are in
[docs/found/Q694d.md](../docs/found/Q694d.md).