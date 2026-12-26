Q694b's region authentication client follows Tranquillity
`Source/OpenSim.Services.Connectors/Authentication/AuthenticationServicesConnector.cs`
(`Initialise` 61–81, `Authenticate` 90–110, `Verify` 112–133, `Release`
135–153, `SetPassword` 155–159, `GetAuthInfo` 161–165, `SetAuthInfo` 167–171
and the `(string)` constructor at 50–53) and
`Source/OpenSim.Services.Interfaces/IAuthenticationService.cs` (the interface at
59–122, with `Authenticate` declared at 67 and 68, `Verify` 78, `Release` 87,
`SetPassword` 98, `GetAuthInfo` 100 and `SetAuthInfo` 102) at Pin10
`7dbaf74dd6d4c520d31875b7e37a31fade29323a` (BSD-3-Clause, copyright
OpenSimulator contributors). Both carry that licence's header text, which
`crates/ferroan-region/src/authentication.rs` keeps with those two paths, the
third it ports from —
`Source/OpenSim.Region.CoreModules/ServiceConnectorsOut/Authentication/RemoteAuthenticationServiceConnector.cs`
— and that revision, over the `OpenSim-NGC/OpenSim-Tranquillity` remote. The
file is new, and it is the region's third service client: the entry
[q694a-remote-admin-exists-user.md](q694a-remote-admin-exists-user.md) records
that P5.76a1 added neither a client nor a configuration section and left both to
this row, and
[remote-admin.md](../crates/ferroan-region/entries/remote-admin.md) carries the
paragraph this row adds rather than editing one of the earlier rows' entries,
which [docs/PORTING.md](../docs/PORTING.md) forbids.

The module reads four more files at the same revision for the behaviour it
reproduces, and ports none of their text:
`Source/OpenSim.Region.CoreModules/ServiceConnectorsOut/Authentication/LocalAuthenticationServiceConnector.cs`
(the `Authenticate` overloads 139–150, `Verify` 152–155, `Release` 157–160 and
the `SetPassword` delegation 162–165 — the mirror image that makes the two
connectors asymmetric, recorded in
[D-Q694b](../docs/decisions/D-Q694b-the-region-auth-client-offers-the-pins-asymmetry.md)),
`Source/OpenSim.Framework/WebUtil.cs` (`DebugLevel` 102, `MaxRequestDiagLength`
129, `LogOutgoingDetail` 561–570, the client construction 295–299 whose timeout
branch at 297 is the row's 30 seconds and whose reply-buffer cap at 298 is not,
the five-argument `MakeRequest` 1227–1228 with its `SEND` dump at 1269–1270 and
the four-argument overload 1315–1319),
`Source/OpenSim.Server.Base/ServerUtils.cs` (`BuildQueryString` 355–414,
`ScanXmlResponse` 471–474 and 477, `ParseXmlResponse` 509–526), and
`Source/OpenSim.ApplicationPlugins.RemoteController/RemoteAdminPlugin.cs`
(`m_requestLock` 54, the catch 232–239, `XmlRpcAuthenticateUserMethod`
1493–1592 with its lock at 1501, the lookup at 1526, the lifetime refusal
1552–1558, the `no authentication module loaded` answer 1560–1565, the
`Authenticate` call 1567 and `String.IsNullOrEmpty` 1568, and the two
`SetPassword` calls at 2587 and 2648). The service side and the shipped
configuration are read the same way and not ported:
`Source/OpenSim.Server.Handlers/Authentication/AuthenticationServerPostHandler.cs`
(`m_AllowSetPassword` 50, the `POST /auth` registration 56, the lifetime
default and clamp 102–109, the method and principal cells 111–122 with
`UUID.TryParse` at 121, and the refused `setpassword` case 136–138),
`Source/OpenSim.Region.Framework/Scenes/Scene.cs` (`m_AuthenticationService`
342, the `AuthenticationService` property 713–720 whose 717 asks the module
graph for one and starts nothing, and the scene-loop thread the
heartbeat-thread field 455 declares and 1685–1687 starts),
`Source/OpenSim.Server.RegionServer/ConfigurationLoader.cs` 307
(the merge route a grid owner's ini takes) and
`Source/OpenSim.Server.RegionServer/AppData/config-include/GridCommon.ini.example`
176–180 (the section and the key the shipped file already sets).

`crates/ferroan-region` gains one module and one configuration key, and the key
is the pin's: `[AuthenticationService] AuthenticationServerURI`, read by
`optional_uri` in `crates/ferroan-region/src/config.rs`, which trims the
whitespace the pin's ini parser trims and keeps the trailing slash the pin's
`Initialise` keeps. The recording is new Ferroan code under the same
[D13](../docs/DECISIONS.md) exception the listener entry records and copies no
C# source: `tools/remote-admin-oracle` builds the pinned connector, runs it
over a pinned `BaseHttpServer` on a free loopback port whose `/auth/plain`
handler is the oracle's own recorder, writes
`fixtures/remote-admin/auth-service.json`, and the module's tests replay it.
The service on the far side is not the pinned service, and the pinned handler
does not run: the five reply literals are the shapes
`AuthenticationServerPostHandler.cs` writes — 285–309 for the `authenticate`
success its case at 133 returns, 263–282 for a refusal and the parameterless
193–213 for a success carrying no token cell — together with what a service
that is not the service answers.
Two pin behaviours are deliberately not carried — the process-wide
`m_requestLock` and the `DebugLevel >= 5` outgoing-form dump, the latter filed
as [TB440](../docs/tranquillity-bugs/tb440-webutil-dumps-the-posted-form-plaintext-password.md)
— and the divergences, the measurements and the one open question are in
[docs/found/Q694b.md](../docs/found/Q694b.md).
