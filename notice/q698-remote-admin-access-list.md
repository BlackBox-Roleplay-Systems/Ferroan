Q698's remote-admin access list, estate reload and the two refreshes follow
Tranquillity
`Source/OpenSim.ApplicationPlugins.RemoteController/RemoteAdminPlugin.cs` at
Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a` (BSD-3-Clause, copyright
OpenSimulator contributors): `XmlRpcAccessListClear` 1977–1997,
`XmlRpcAccessListAdd` 1999–2046, `XmlRpcAccessListRemove` 2048–2096,
`XmlRpcAccessListList` 2098–2127, `XmlRpcEstateReload` 2129–2143,
`XmlRpcRefreshSearch` 2310–2334 and `XmlRpcRefreshMap` 2336–2363, registered at
157–161, 164 and 165. `XmlRpcConsoleCommandMethod` 1963–1975 is read for its
registration rule at 176–177 and its body is not ported.
`crates/ferroan-region/src/remote_admin.rs` keeps that notice with those paths
and that revision, and the file is not new: the entry
[q688-remote-admin-listener.md](q688-remote-admin-listener.md) records it for
the listener, and the members these bodies run inside — `InvokeXmlRpcMethod`,
`FailIfRemoteAdminNotAllowed` and `CheckStringParameters` — are already ported
there and carried by the rows the crate's own entry
[remote-admin.md](../crates/ferroan-region/entries/remote-admin.md) names. This
row adds the bodies between them and records them in its own entry rather than
by editing one, which [docs/PORTING.md](../docs/PORTING.md) forbids.

The access-list bodies read three further files at the same revision, for what
they do and for the more of what they do not inherit:
`Source/OpenSim.Framework/EstateSettings.cs` (`AddEstateUser` 324–331,
`RemoveEstateUser` 333–336 and `RemoveBan` 448–452, none of which the pin's
remote-admin route calls, each body assigning the estate's own array back),
`Source/OpenSim.Framework/Constants.cs` (`MaxEstateAccessIds` 37 and the
`EstateAccessLimits` table 99–107, the cap the estate delta carries and this
route does not) and
`Source/OpenSim.Region.CoreModules/World/Estate/EstateManagementModule.cs` (the
allow add branch 960–993 and the allow remove branch 995–1013, which are the
two helpers above and the cap this route omits). No text of any of the three is
copied here. The frame door the edits reach is the estate allow list's own,
recorded by [q619-estate-allow-list.md](q619-estate-allow-list.md) and
[q617-estate-manager-delta.md](q617-estate-manager-delta.md) for the settings
file, and the map refresh reaches the upload Q675 ports at 2351–2354, recorded
by [q675-map-upload.md](q675-map-upload.md).

`tools/remote-admin-oracle` is new Ferroan code under the same
[D13](../docs/DECISIONS.md) exception the listener entry records and copies no
C# source: its access-list section runs the pin's own plugin methods against a
stub account and estate service and writes `fixtures/remote-admin/acl.json`,
which [crates/ferroan-region/tests/acl.rs](../crates/ferroan-region/tests/acl.rs)
replays against those recorded bytes. The divergences the port carries, and the
one the row's own text asserts and the pin does not, are in
[docs/found/Q698.md](../docs/found/Q698.md); the split quirk both name bodies
share is
[TB450](../docs/tranquillity-bugs/tb450-an-access-list-name-with-two-spaces-resolves-to-an-empty-last-name.md).
