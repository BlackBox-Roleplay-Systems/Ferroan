Q694c's remote-admin create user follows Tranquillity
`Source/OpenSim.ApplicationPlugins.RemoteController/RemoteAdminPlugin.cs`
(`XmlRpcCreateUserMethod` 1165–1230, the `CreateUser` helper behind it
2561–2629, and the two names `admin_create_user` 144 and `admin_create_user_email`
145 registered to the one method) at Pin10
`7dbaf74dd6d4c520d31875b7e37a31fade29323a` (BSD-3-Clause, copyright OpenSimulator
contributors). `crates/ferroan-region/src/create_user.rs` is a new file derived
from the pin and retains that notice with those paths and that revision; the paths
it names beside the plugin include
`Source/OpenSim.Region.Framework/Scenes/Scene.cs`, whose `InventoryService` getter
(636–652) the file quotes verbatim, the throw text being the pin's own words.
`RemoteAdminPlugin.cs` joins the source the entries
[q688-remote-admin-listener.md](q688-remote-admin-listener.md),
[q689-remote-admin-create-region.md](q689-remote-admin-create-region.md),
[q690-remote-admin-region-lifecycle.md](q690-remote-admin-region-lifecycle.md),
[q692-remote-admin-shutdown-and-restart.md](q692-remote-admin-shutdown-and-restart.md),
[q693-remote-admin-agents-and-teleport.md](q693-remote-admin-agents-and-teleport.md)
and [q694a-remote-admin-exists-user.md](q694a-remote-admin-exists-user.md) already
carry for the listener and its method bodies. This row adds the create-user body
into the listener's dispatch and records it in its own crate entry
[remote-admin.md](../crates/ferroan-region/entries/remote-admin.md) rather than by
editing an earlier row's entry or the shared [NOTICE.md](../NOTICE.md) list, which
[docs/PORTING.md](../docs/PORTING.md) 69 forbids; the crate entry rests on
[D-Q790](../docs/decisions/D-Q790-docs-one-file-per-entry.md) and
[D-Q797](../docs/decisions/D-Q797-architecture-testing-and-oracle-entry-files.md),
which leave `ARCHITECTURE.md`'s generated table to `cargo xtask fold-entries`.

The two interfaces the header names beside the plugin, and
`Source/OpenSim.Framework/Util.cs`, are read at the same revision for the
behaviour the body reproduces and port little of their text:
`Source/OpenSim.Services.Interfaces/IUserAccountService.cs` (`UserAccount`'s
`ToKeyValuePairs` 172–197, the `LocalToGrid` initializer 93 and the `ServiceURLs`
concatenation 189–194 over the three empty keys `CreateUser`
2576–2579 installs), which joins the entries
[q689-remote-admin-create-region.md](q689-remote-admin-create-region.md),
[q813a-user-account-service-oracle.md](q813a-user-account-service-oracle.md) and
[q694a-remote-admin-exists-user.md](q694a-remote-admin-exists-user.md) already
carry; `Source/OpenSim.Services.Interfaces/IGridService.cs` (the `GridRegion` kvp
constructor's RegionID from `uuid` 328–329 and a region whose id the constructor
leaves at `UUID.Zero` 258); and `Source/OpenSim.Framework/Util.cs`
(`RegionToWorldLoc` 450–453 and `UnixTimeSinceEpoch` 1143–1147) for the
world-position shift and the account's `Created`. The parameter checks the body
runs — `check_strings`, `check_integers`, `convert_to_u32`, `member` and
`cast_string` — are `create_region.rs`'s, widened to `pub(crate)` for this row and
carrying the same recorded texts.

The four client calls the new bodies make port from connectors already in the
notices and are added to the region's existing clients rather than copied:
`Source/OpenSim.Services.Connectors/UserAccounts/UserAccountServicesConnector.cs`
(`StoreUserAccount` 311–337, its catch answering a failed call a null 364–400)
becomes `crates/ferroan-region/src/grid.rs`'s `store_user_account`;
`Source/OpenSim.Services.Connectors/Grid/GridServicesConnector.cs`
(`GetRegionByPosition` 257–290 and `GetDefaultRegions` 476–523, both answering the
connector's null or empty list from the catch at 285–289) becomes grid.rs's
`region_id_by_position` and `default_region_ids`; and
`Source/OpenSim.Services.Connectors/Inventory/XInventoryServicesConnector.cs`
(`CreateUserInventory` 148–153 over the `CheckReturn` it answers with, and
`MakePostDicRequest` 791, whose rethrow at 835–847 is the transport and status face
the create now answers with an `Err`) becomes
`crates/ferroan-region/src/inventory.rs`'s `create_user_inventory`. Each joins the
entries [crates-ferroan-region-ports.md](crates-ferroan-region-ports.md),
[crates-ferroan-region-inventory.md](crates-ferroan-region-inventory.md),
[q645-world-map-blocks.md](q645-world-map-blocks.md),
[q725-estate-connector.md](q725-estate-connector.md),
[q73-rez-from-inventory.md](q73-rez-from-inventory.md) and
[q694a-remote-admin-exists-user.md](q694a-remote-admin-exists-user.md) already
carry. The authentication the password step reaches is
[q694b-region-authentication-client.md](q694b-region-authentication-client.md)'s
and is read, not ported: `AuthenticationServicesConnector.SetPassword` 155–159
answers the connector's own false without posting.

`crates/ferroan-region` gains the one new module `create_user.rs` and the four
client methods above; it adds no configuration key, no new bound and no new
dependency. The outgoing service calls carry the pin connector's own 30 s transport
deadline, as [region.account-lookup-jobs](../docs/limits/region.account-lookup-jobs.md)
and [q694b's entry](q694b-region-authentication-client.md) record, so no limit id is
added, and the password is the one value the pin never puts in a log, an error text
or the `setaccount` call, and neither does Ferroan. The recording is new Ferroan
code under the same [D13](../docs/DECISIONS.md) exception the listener entry
records and copies no C# source: `tools/remote-admin-oracle` builds the pinned
plugin's `CreateUser` against a real pinned `Scene` whose services are recording
stubs, writes the twenty-one cases of
[fixtures/remote-admin/create-user.json](../fixtures/remote-admin/create-user.json),
and [crates/ferroan-region/tests/create_user.rs](../crates/ferroan-region/tests/create_user.rs)
replays each through `RemoteAdmin::handle` against the recorded reply bytes, posted
form fields and log lines. The fixture carries no stack trace, spells the random
principal a `<uuid>` placeholder and the wall-clock `Created` second `<created>`, so it
does not drift the way the region fixtures do, and records the `ToKeyValuePairs` cells
`UserAccountServicesConnector.StoreUserAccount` 311–337 posts as `account_cells` beside each
case, so the replay compares every cell Ferroan puts on the wire against the pin's and refuses
one the pin does not name. The one case whose inventory post fails at the transport
carries its error text as an `<error-text>` token beside an `error_text` note, because
the pin's own message there is its HTTP client's and no port can spell it; the replay
requires Ferroan's error member present and non-empty rather than equal. The
divergences the port carries — `UpdateUserAppearance` 1215 left to Q695, the un-taken
request lock, the always-present grid service that homes a zero region at the grid's
default and then this region's, the `[Modules]` gate Q694b left latent that
`create_user.rs` 262 makes observable, and that error text — are in
[docs/found/Q694c.md](../docs/found/Q694c.md).
