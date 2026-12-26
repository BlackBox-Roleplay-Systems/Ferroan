Q694a's remote-admin `admin_exists_user` follows Tranquillity
`Source/OpenSim.ApplicationPlugins.RemoteController/RemoteAdminPlugin.cs`
(`XmlRpcUserExistsMethod` 1264–1301, registered as `admin_exists_user` at 146,
and the remarks table above it at 1250–1262) at Pin10
`7dbaf74dd6d4c520d31875b7e37a31fade29323a` (BSD-3-Clause, copyright OpenSimulator
contributors). `crates/ferroan-region/src/remote_admin.rs` keeps that notice with
those paths and that revision, and the file is not new: the entry
[q688-remote-admin-listener.md](q688-remote-admin-listener.md) records it for the
listener, and the three members this body runs inside — `InvokeXmlRpcMethod`
215–242, `FailIfRemoteAdminNotAllowed` 244–259 and `CheckStringParameters`
2431–2446 — are already ported there and carried by the rows the crate's own
entry [remote-admin.md](../crates/ferroan-region/entries/remote-admin.md) names;
this row adds the body between them and records it in its own entry rather than
by editing one, which [docs/PORTING.md](../docs/PORTING.md) forbids.

The body reads three more files at the same revision for the behaviour it
reproduces, and ports none of their text:
`Source/OpenSim.Services.Interfaces/IUserAccountService.cs` (`UserAccount`
36–90 and the dictionary constructor's `UUID.TryParse` of `PrincipalID`
125–134, the acceptance
[crates/ferroan-region/src/grid.rs](../crates/ferroan-region/src/grid.rs)'s
`principal_id` already reads),
`Source/OpenSim.Services.Interfaces/IGridUserService.cs` (`GridUserInfo` 35–100,
the `Login` field 48, the `DateTime.TryParse` of the wire cell 72–73 and the
`Login.ToString()` 95 that puts it there), and
`Source/OpenSim.Framework/Util.cs` (`UnixEpoch` 185–186, `ToUnixTime` 1157–1161
and `ToDateTime` 1170–1173). The two clients the region already had are read for
the requests and replies they make and not copied:
`Source/OpenSim.Services.Connectors/UserAccounts/UserAccountServicesConnector.cs`
(`GetUserAccount` 89–102 and `SendAndGetReply` 364–400) and
`Source/OpenSim.Services.Connectors/GridUser/GridUserServicesConnector.cs`
(`GetGridUserInfo` 210–240 and `Create` 307–310), with
`Source/OpenSim.Server.Base/ServerUtils.cs` 509–526 (`ParseXmlResponse`, the
empty-reply rule both connectors' nulls come from) and
`Source/OpenSim.Framework/WebUtil.cs` 426 (the `new Uri` that refuses a relative
server address before any socket). Where the pin's region resolves the two
services is read the same way and not ported:
`Source/OpenSim.Region.Framework/Scenes/Scene.cs` 344, 347, 735–736 and
762–763, `SceneManager.cs` 121–135 (`CurrentOrFirstScene`) and
`Source/OpenSim.Framework/RegionInfo.cs` 66 and 703 (`ScopeID`).

`crates/ferroan-services` gains one function, `griduser::parse_general_date`,
which reads the `Login` cell the pin's `DateTime.TryParse` reads and is measured
against the texts the pinned runtime writes rather than against strings written
beside it: `tools/remote-admin-oracle` records both spellings
[D37](../docs/decisions/D37-grid-user-login-and.md) names for five instants in
`fixtures/remote-admin/user-exists.json`'s `login` section, and
`crates/ferroan-region/tests/user_exists.rs` compares Ferroan's answer against
those recorded texts. The oracle is new Ferroan code under the same
[D13](../docs/DECISIONS.md) exception the listener entry records and copies no C#
source; its user-exists section reaches the pin's own
`UserAccountServicesConnector` for the one case whose account service does not
answer, so that case's null is the production connector's and not a stub's. The
divergences the port carries, and the one it decides not to carry, are in
[docs/found/Q694a.md](../docs/found/Q694a.md).