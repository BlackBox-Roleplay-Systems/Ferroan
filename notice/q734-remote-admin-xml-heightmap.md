Q734's remote-admin XML and heightmap (P5.77a) follows Tranquillity
`Source/OpenSim.ApplicationPlugins.RemoteController/RemoteAdminPlugin.cs` (the
four bodies: `XmlRpcLoadHeightmapMethod` 483-519 with its `accepted` true at
507 and the `LoadHeightmap` call at 509, `XmlRpcSaveHeightmapMethod` 521-556
with its `accepted` true at 541, `XmlRpcLoadXMLMethod` 1829-1881 with the lock
at 1836, the dispatch at 1856-1868, the hardcoded `newIDS` at 1859 and the
catch at 1872-1877, `XmlRpcSaveXMLMethod` 1883-1932 with its catch at
1924-1929, and the `LoadHeightmap` helper 2665-2698 with the absolute-URI gate
at 2679, the URL log at 2681 and the file-type substring at 2686),
`Source/OpenSim.Region.CoreModules/World/Terrain/TerrainModule.cs`
(`LoadFromFile` 355-400 with the size gate 366-371, the `LogDebug` 372, the
channel assignments 373-374, the `UpdateBakedMap` 375 and the file-not-found
log and throw 384-385; `LoadFromStream` 434-438 with its `URIFetch` call at
436, 440-443 with the zero-vector forward at 442 and 450-478 with the ungated
`Merge` at 462, the loader catch at 465 and the `UpdateBakedMap` at 463;
`SaveToFile` 406-427 with the gate at 412, the write at 414 and the module
catch at 420; `UpdateBakedMap` 752-759; `URIFetch` 510-513),
`Source/OpenSim.Framework/WebUtil.cs` (`OpenHttpStream` 402-422,
`GetLegacyHttpClient` 333-349 with the `Timeout` 344 and the declared
`MaxResponseContentBufferSize` 345, `CreateLegacyHttpHandler` 351-359 and
`SetupHTTPClients` 143-276),
`Source/OpenSim.Framework.Servers/BaseOpenSimServer.cs`
(`m_NoVerifyCertChain` and `m_NoVerifyCertHostname` 72-73,
`ValidateServerCertificate` 75-91 and `StartupSpecific` 95-106) and
`Source/OpenSim.Region.Framework/Scenes/Serialization/SceneXmlLoader.cs`
(`LoadPrimsFromXml` 44-80 with the open gate 49, the reader 51-56, the node
walk 58-73, the `newIDS` reset 65, the add 72 and the unopenable throw 78;
`DeserializeGroupFromXml2` 225-228; `SavePrimsToXml` 82-101 with the scene
lines 87 and 98, `GetEntities` 89 and the per-group write 94;
`SavePrimsToXml2` 128-132; `SavePrimListToXml2` 166-185 and 188-219 with the
writer 190, the scene lines 193 and 217, the commented `WriteLine`s 209 and
211 around the `SOGToXml2` write 210 and the flush 218; `LoadPrimsFromXml2`
235-240 and 261-285 with the reader 265-267, the walk 269-283 and the
startScripts 276-283), at
OpenSim-NGC/OpenSim-Tranquillity
`7dbaf74dd6d4c520d31875b7e37a31fade29323a` (Pin10, BSD-3-Clause, copyright
Contributors, http://opensimulator.org/;
[licenses/OpenSimulator-BSD-3-Clause.txt](../licenses/OpenSimulator-BSD-3-Clause.txt)).
`BaseOpenSimServer.cs` and `SceneXmlLoader.cs` carried no entry under
[notice/](../notice/) before this row; this file records them.
`RemoteAdminPlugin.cs`, `TerrainModule.cs` and `WebUtil.cs` already carry
notice entries for other rows; this row reads them for the four bodies, the
terrain pair and the bounded fetch and edits none of them.

`crates/ferroan-region/src/admin_fetch.rs`,
`crates/ferroan-scene/src/frame/scene_admin_xml.rs` and
`crates/ferroan-scene/src/frame/scene_admin_heightmap.rs` are new files
derived from those lines and retain the OpenSimulator notice with those paths
and revisions, plus the Ferroan MIT line for the changes. The row's other
files already carry the notice: `crates/ferroan-region/src/remote_admin.rs`
gains the four bodies above, which the entry
[remote-admin.md](../crates/ferroan-region/entries/remote-admin.md) names;
`crates/ferroan-scene/src/terrain_formats.rs` gains the file-level load,
decode and save siblings the heightmap pair runs, following `LoadFromFile`
355-400, `LoadFromStream` 440-443 and 450-478, `SaveToFile` 406-427 and
`SaveToStream` 562-580, with the Q733 and Q215 format readers as the decoders
and no second reader beside them; and the frame wiring around the three — the
scene frame's dispatch arms, the heightmap install drain and the scene XML
walks — is new Ferroan code that follows the pin, not copied text. The sources
the walks read for behaviour and port no text from are
`SceneObjectSerializer.cs` (`FromOriginalXmlFormat` 56-75 with the
catch-to-null 67-72, `FromXml2Format` 277-349 and the `doScriptStates`
delegation 164-175), `SceneManager.cs` (the four serialiser hops —
`SaveCurrentSceneToXml` 224-228, `LoadCurrentSceneFromXml` 236-240,
`SaveCurrentSceneToXml2` 246-250 and `LoadCurrentSceneFromXml2` 261-265),
`Scene.cs` (`AddNewSceneObject` 2821-2824 and its three-argument form
2839-2848), `SceneGraph.cs` (`AddNewSceneObject` 376-386 and `AddSceneObject`
444-534 with the null gate 446-450, the zero-uuid refusal 451-456, the
already-held refusal 458-463 and the clamp loop 474-487),
`SceneObjectGroup.cs` (`AttachToScene` 2378-2413 with the stamp 2381, the
root `LocalId` 2385-2386 and the children loop 2391-2406, and `ResetIDs`
3971-3983) and `SceneObjectPart.cs` (`ResetIDs` 3242-3249); each of those is
already recorded under [notice/](../notice/) for other rows. The three bounds
are Ferroan's own where the pin has none (`remote-admin.scene-xml-bytes`, and
the file read behind it stops one byte past the bound so the charge guards an
allocation) and the pin's own declared numbers where it has them
(`remote-admin.url-fetch-bytes`, `remote-admin.url-fetch-timeout`); each keeps
its own file under [docs/limits/](../docs/limits/).

`tools/remote-admin-oracle` is extended, not new: its entry
[remote-admin.md](../docs/testing/oracles/remote-admin.md) records the tool
and its README the stdout contract, and this row adds the `xml-heightmap`
recording set —
[fixtures/remote-admin/xml-heightmap.json](../fixtures/remote-admin/README.md),
48 cases over the kitted and bare scene hosts, the URL cases' bodies served by
the tool's loopback file server, and the three direction-A readings in which
the pinned C# loads the files Ferroan wrote — plus the new C# the readings
run, which is Ferroan code under the same
[D13](../docs/DECISIONS.md) exception the listener entry records and copies no
C# source. `cargo xtask remote-admin generate|verify` records or checks it.
The crate entries
[scene-admin-xml-q734.md](../crates/ferroan-scene/entries/scene-admin-xml-q734.md)
and
[scene-admin-heightmap-q734.md](../crates/ferroan-scene/entries/scene-admin-heightmap-q734.md)
beside [terrain.md](../crates/ferroan-scene/entries/terrain.md) describe the
scene side, the architecture rows
[017-ferroan-region.md](../docs/architecture/entries/implemented/017-ferroan-region.md)
and
[018-ferroan-scene.md](../docs/architecture/entries/implemented/018-ferroan-scene.md)
the crates' lines, and [docs/found/Q734.md](../docs/found/Q734.md) the row's
findings; the pin's two defects sit in their own files,
[tb437](../docs/tranquillity-bugs/tb437-a-url-raw32-load-throws-on-the-stream-s-length.md)
and
[tb438](../docs/tranquillity-bugs/tb438-the-file-not-found-message-is-missing-its-closing-bracket.md).
This entry records the row's sources in its own file rather than by editing
one, which [docs/PORTING.md](../docs/PORTING.md) and
[D-Q790](../docs/decisions/D-Q790-docs-one-file-per-entry.md) forbid.
