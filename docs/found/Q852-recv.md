# Q852 — the 222 receive packets

The pin's `LLClientView` static handler dictionary (`LLClientView.cs` 8487–8752), one row per entry in dictionary order, each followed from its circuit arm to the effect it posts. Ferroan line numbers are at `a242fe86e4`; pin line numbers at `7dbaf74dd6`. The legend, the gaps-with-no-row list and the estate and GenericMessage tables are in [Q852.md](Q852.md).

| Packet | Pin handler | Ferroan | Verdict | Row that owns the rest |
|---|---|---|---|---|
| AgentUpdate | `LLClientView.cs:8821` | `circuit.rs:3906` | does | — |
| ViewerEffect | `LLClientView.cs:9026` | — | nothing — dropped; legacy viewer effects | no row |
| VelocityInterpolateOn | `LLClientView.cs:9055` | — | nothing — dropped; the pin's handler only sets `m_VelocityInterpolate` (9055–9058) | no row |
| VelocityInterpolateOff | `LLClientView.cs:9050` | — | nothing — dropped; the pin's handler only clears `m_VelocityInterpolate` | no row |
| AgentCachedTexture | `LLClientView.cs:12526` | `circuit.rs:4663` | does | — |
| MultipleObjectUpdate | `LLClientView.cs:12622` | `circuit.rs:4335` | does — the arm posts `SceneCall::MultipleObjectUpdate` | — |
| MoneyTransferRequest | `LLClientView.cs:8901` | — | nothing — dropped; parity: the pin's `MoneyTransferAction` body is empty (`money.rs:77–120` records it) | — |
| ParcelBuy | `LLClientView.cs:8957` | `circuit.rs:3536` | does — the arm posts `SceneCall::ParcelBuy` | — |
| RegionHandshakeReply | `LLClientView.cs:9311` | `circuit.rs:3883` | does | — |
| SetAlwaysRun | `LLClientView.cs:9450` | `circuit.rs:3914` | does | — |
| AgentAnimation | `LLClientView.cs:9465` | `circuit.rs:3910` | does | — |
| AgentThrottle | `LLClientView.cs:9596` | `circuit.rs:3901` | does | — |
| AgentPause | `LLClientView.cs:9603` | `circuit.rs:3423` | does | — |
| AgentResume | `LLClientView.cs:9608` | `circuit.rs:3425` | does | — |
| ObjectImage | `LLClientView.cs:9860` | `circuit.rs:4349` | does — the arm posts `SceneCall::PrimAppearance` | — |
| ObjectGrab | `LLClientView.cs:9890` | `circuit.rs:4513` | partly — the arm posts `ObjectGrab`; the pin converts every SurfaceInfo and `ProcessObjectGrab` takes the first only (`circuit.rs:4513` comment); the grab movement itself (`CanMoveObject`, `GrabMovement`, `SendGroupTerseUpdate`, `ReleaseGrab`, `ReleaseSpin`) is left out | P4.20a (the handler); the movement part: no row — Q837's text names it as owned by none |
| ObjectGrabUpdate | `LLClientView.cs:9917` | `circuit.rs:4538` | partly — the arm posts `ObjectGrabUpdate`; `GrabOffsetInitial` and `TimeSinceLast` do not ride to the movement the pin runs here (`circuit.rs:4538` comment) | P4.20a (the handler); the movement part: no row — Q837's text names it as owned by none |
| ObjectSpinStart | `LLClientView.cs:9973` | — | nothing — dropped; spin tool | no row |
| ObjectSpinUpdate | `LLClientView.cs:9981` | — | nothing — dropped; spin tool | no row |
| ObjectSpinStop | `LLClientView.cs:9992` | — | nothing — dropped; spin tool | no row |
| ObjectDescription | `LLClientView.cs:10000` | `circuit.rs:4149` | does — the arm posts `SceneCall::ObjectDescription` | — |
| ObjectName | `LLClientView.cs:10011` | `circuit.rs:4139` | does — the arm posts `SceneCall::ObjectName` | — |
| ObjectPermissions | `LLClientView.cs:10022` | `circuit.rs:4463` | does — the arm posts `SceneCall::PrimPermissions` | — |
| Undo | `LLClientView.cs:10053` | — | nothing — dropped; legacy edit undo/state family | no row |
| UndoLand | `LLClientView.cs:10063` | — | nothing — dropped; legacy edit undo/state family | no row |
| Redo | `LLClientView.cs:10069` | — | nothing — dropped; legacy edit undo/state family | no row |
| RequestObjectPropertiesFamily | `LLClientView.cs:10100` | `circuit.rs:3955` | does — the arm posts `SceneCall::PropertiesFamily` | — |
| ScriptAnswerYes | `LLClientView.cs:10121` | `circuit.rs:3935` | does — the arm posts `SceneCall::ScriptAnswer` | — |
| ObjectClickAction | `LLClientView.cs:10127` | `circuit.rs:4415` | does — the arm posts `SceneCall::PrimAppearance` | — |
| ObjectMaterial | `LLClientView.cs:10141` | `circuit.rs:4427` | does — the arm posts `SceneCall::PrimAppearance` | — |
| RequestImage | `LLClientView.cs:10159` | — | nothing — dropped; parity route: textures fetch over the `GetTexture`/`GetMesh` caps (`caps_policy.rs:161–177`) | P2.0d7 |
| TransferRequest | `LLClientView.cs:10192` | — | nothing — dropped; opening a notecard or a script, and a plain asset by id — `TransferInfo` and `TransferPacket` are also never sent. Not a transfer between two avatars | Q939 |
| ConfirmXferPacket | `LLClientView.cs:10360` | `circuit.rs:4966` | does — the arm posts `SceneCall::XferConfirm`; P5.18j (Q735) shows TODO; the arm is on main | — |
| UUIDNameRequest | `LLClientView.cs:10805` | `circuit.rs:3899` | does | — |
| RegionHandleRequest | `LLClientView.cs:10822` | — | nothing — dropped; HG handle lookup — its reply `RegionIDAndHandleReply` is also never sent | no row |
| ParcelAccessListRequest | `LLClientView.cs:10838` | `circuit.rs:3813` | does | — |
| ParcelAccessListUpdate | `LLClientView.cs:10846` | `circuit.rs:3820` | does — the arm posts `SceneCall::ParcelAccessUpdate` | — |
| ParcelPropertiesRequest | `LLClientView.cs:10873` | `circuit.rs:3809` | does | — |
| RequestRegionInfo | `LLClientView.cs:11352` | `circuit.rs:4908` | does — the arm posts `SceneCall::RequestRegionInfo` | — |
| AgentFOV | `LLClientView.cs:11549` | — | nothing — dropped; sets `c.FOV` and fires `OnAgentFOV` (11549–11560) | no row |
| MapItemRequest | `LLClientView.cs:11569` | — | nothing — dropped | P6.23b |
| TransferAbort | `LLClientView.cs:11586` | — | parity — the pin's handler (11586–11588) is empty, so there is nothing to drop. Not a transfer between two avatars | Q939 |
| AgentHeightWidth | `LLClientView.cs:11691` | — | nothing — dropped; **P2.0a's DONE row says it accepts `AgentHeightWidth` and no arm exists** | P2.0a (claim vs code) |
| LogoutRequest | `LLClientView.cs:12501` | `circuit.rs:4929` | does | — |
| UUIDGroupNameRequest | `LLClientView.cs:8967` | — | nothing — dropped; group-name resolution by UUID | no row |
| ObjectGroup | `LLClientView.cs:9016` | — | nothing — dropped | P2.13a (names it) |
| GenericMessage | `LLClientView.cs:8983` | — | nothing — dropped; the UDP dispatch (`m_genericPacketHandlers`) is not ported — all six registered methods are dead (table below); `AvatarPacket::GenericMessage` exists for sending only | no row |
| MuteListRequest | `LLClientView.cs:11590` | — | nothing — dropped; the mute list is not ported | P6.35a |
| UpdateMuteListEntry | `LLClientView.cs:11606` | — | nothing — dropped; the mute list is not ported | P6.35a |
| RemoveMuteListEntry | `LLClientView.cs:11615` | — | nothing — dropped; the mute list is not ported | P6.35a |
| AvatarPropertiesRequest | `LLClientView.cs:9060` | — | nothing — dropped; the region's UDP profile route is not ported — the grid-side profile service is separate | no row |
| ChatFromViewer | `LLClientView.cs:9066` | `circuit.rs:3449` | does | — |
| AvatarPropertiesUpdate | `LLClientView.cs:9086` | — | nothing — dropped; the region's UDP profile route is not ported | no row |
| ScriptDialogReply | `LLClientView.cs:9107` | — | nothing — dropped; viewer script control — branch `feat/q846-viewer-script-control` is in flight with no row; script events do go out as `AvatarPacket::ScriptControlChange`/`ScriptQuestion` | no row |
| ImprovedInstantMessage | `LLClientView.cs:9126` | `circuit.rs:4041` | does — the arm posts `SceneCall::InventoryOffer` | — |
| AcceptFriendship | `LLClientView.cs:9151` | — | nothing — dropped; the friendship and calling-card family; the grid-side friends service is done, the HG region friends module is P1.14d2 (Q37d2, TODO) | no row |
| DeclineFriendship | `LLClientView.cs:9169` | — | nothing — dropped; the friendship and calling-card family; the grid-side friends service is done, the HG region friends module is P1.14d2 (Q37d2, TODO) | no row |
| TerminateFriendship | `LLClientView.cs:9175` | — | nothing — dropped; the friendship and calling-card family; the grid-side friends service is done, the HG region friends module is P1.14d2 (Q37d2, TODO) | no row |
| RezObject | `LLClientView.cs:9197` | `circuit.rs:4020` | does — the arm posts `SceneCall::RezObject` | — |
| DeRezObject | `LLClientView.cs:9217` | `circuit.rs:3974` | does — the arm posts `SceneCall::DeRezDelete` | — |
| RezRestoreToWorld | `LLClientView.cs:9277` | — | nothing — dropped; god restore | no row |
| ModifyLand | `LLClientView.cs:9283` | `circuit.rs:3664` | does — the arm posts `SceneCall::ModifyTerrain` | — |
| AgentWearablesRequest | `LLClientView.cs:9325` | `circuit.rs:4659` | does | — |
| AgentSetAppearance | `LLClientView.cs:9331` | `circuit.rs:4665` | does | — |
| AgentIsNowWearing | `LLClientView.cs:9364` | — | nothing — dropped; wearing-state sync | no row |
| RezSingleAttachmentFromInv | `LLClientView.cs:9382` | `circuit.rs:4203` | does — the arm posts `SceneCall::RezSingleAttachmentFromInv` | — |
| RezMultipleAttachmentsFromInv | `LLClientView.cs:9389` | `circuit.rs:4225` | does — the arm posts `SceneCall::RezMultipleAttachmentsFromInv` | — |
| DetachAttachmentIntoInv | `LLClientView.cs:9402` | `circuit.rs:4316` | does — the arm posts `SceneCall::DetachAttachmentIntoInv` | — |
| ObjectAttach | `LLClientView.cs:9414` | `circuit.rs:4249` | does — the arm posts `SceneCall::ObjectAttach` | — |
| ObjectDetach | `LLClientView.cs:9424` | `circuit.rs:4272` | does — the arm posts `SceneCall::ObjectDetach` | — |
| ObjectDrop | `LLClientView.cs:9437` | `circuit.rs:4292` | does — the arm posts `SceneCall::ObjectDrop` | — |
| CompleteAgentMovement | `LLClientView.cs:9456` | `circuit.rs:3341` | does | — |
| AgentRequestSit | `LLClientView.cs:9477` | `circuit.rs:3918` | does — the arm posts `SceneCall::SitRequest` | — |
| AgentSit | `LLClientView.cs:9493` | `circuit.rs:3930` | does — the arm posts `SceneCall::AgentSit` | — |
| SoundTrigger | `LLClientView.cs:9516` | `circuit.rs:4640` | does — the arm posts `SceneCall::SoundTrigger` | — |
| AvatarPickerRequest | `LLClientView.cs:9527` | — | nothing — dropped; the UDP avatar picker | P6.46 |
| AgentDataUpdateRequest | `LLClientView.cs:9538` | `circuit.rs:4705` | does | — |
| UserInfoRequest | `LLClientView.cs:9544` | — | nothing — dropped; the region's UDP profile route is not ported | no row |
| UpdateUserInfo | `LLClientView.cs:9556` | — | nothing — dropped; the region's UDP profile route is not ported | no row |
| SetStartLocationRequest | `LLClientView.cs:9570` | `circuit.rs:3863` | does — the arm posts `SceneCall::SetHome` | — |
| ForceScriptControlRelease | `LLClientView.cs:9614` | — | nothing — dropped; viewer script control — branch `feat/q846-viewer-script-control` is in flight with no row; script events do go out as `AvatarPacket::ScriptControlChange`/`ScriptQuestion` | no row |
| ObjectLink | `LLClientView.cs:9623` | `circuit.rs:4486` | does — the arm posts `SceneCall::ObjectLink` | — |
| ObjectDelink | `LLClientView.cs:9641` | `circuit.rs:4501` | does — the arm posts `SceneCall::ObjectDelink` | — |
| ObjectAdd | `LLClientView.cs:9658` | `circuit.rs:4010` | does — the arm posts `SceneCall::ObjectAdd` | — |
| ObjectShape | `LLClientView.cs:9673` | `circuit.rs:4370` | does — the arm posts `SceneCall::PrimAppearance` | — |
| ObjectExtraParams | `LLClientView.cs:9710` | `circuit.rs:4401` | does — the arm posts `SceneCall::PrimAppearance` | — |
| ObjectDuplicate | `LLClientView.cs:9725` | `circuit.rs:4591` | does — the arm posts `SceneCall::ObjectDuplicate` | — |
| RequestMultipleObjects | `LLClientView.cs:9743` | `circuit.rs:3887` | does | — |
| ObjectSelect | `LLClientView.cs:9754` | `circuit.rs:3965` | does — the arm posts `SceneCall::ObjectSelect` | — |
| ObjectDeselect | `LLClientView.cs:9768` | `circuit.rs:4193` | does — the arm posts `SceneCall::ObjectDeselect` | — |
| ObjectPosition | `LLClientView.cs:9781` | — | nothing — dropped | no row |
| ObjectScale | `LLClientView.cs:9793` | — | nothing — dropped; deprecated at the pin ('DEPRECATED', 9793–9819) — the wired edit path is `MultipleObjectUpdate` (4335) and `ObjectFlagUpdate` | — |
| ObjectRotation | `LLClientView.cs:9805` | — | nothing — dropped; deprecated at the pin ('DEPRECATED', 9793–9819) — the wired edit path is `MultipleObjectUpdate` (4335) and `ObjectFlagUpdate` | — |
| ObjectFlagUpdate | `LLClientView.cs:9817` | `circuit.rs:4439` | does — the arm posts `SceneCall::PrimFlags` | — |
| ObjectDeGrab | `LLClientView.cs:9946` | `circuit.rs:4568` | partly — the arm posts `ObjectDeGrab`; the release and spin movement is left out | P4.20a (the handler); the movement part: no row — Q837's text names it as owned by none |
| ObjectDuplicateOnRay | `LLClientView.cs:10079` | — | nothing — dropped | no row |
| ObjectIncludeInSearch | `LLClientView.cs:10110` | — | nothing — dropped | no row |
| AssetUploadRequest | `LLClientView.cs:10334` | — | nothing — dropped; parity route: uploads run over HTTP on the `NewFileAgentInventory` uploader URL (`fetch_caps.rs:592–612`) | R3, R17 |
| RequestXfer | `LLClientView.cs:10348` | `circuit.rs:4940` | does — the arm posts `SceneCall::XferRequest`; P5.18j (Q735) shows TODO; the arm and `AvatarPacket::Xfer` are on main | — |
| SendXferPacket | `LLClientView.cs:10354` | — | nothing — dropped; the legacy UDP upload-chunk route; downloads go out as `AvatarPacket::Xfer` | R3, R17 |
| AbortXfer | `LLClientView.cs:10366` | `circuit.rs:4979` | does — the arm posts `SceneCall::XferAbort`; P5.18j (Q735) shows TODO; the arm is on main | — |
| CreateInventoryFolder | `LLClientView.cs:10372` | — | nothing — dropped; creation is covered by the `NewFileAgentInventory` caps route (`caps_policy.rs:59`) | P2.0d7 |
| UpdateInventoryFolder | `LLClientView.cs:10381` | — | nothing — dropped; no granted caps route and no arm — inventory rename, move, flags, copy, link, delete and task inventory have no route; the BunchOfCaps `Update*Inventory` caps are not granted either | no row |
| MoveInventoryFolder | `LLClientView.cs:10398` | — | nothing — dropped; no granted caps route and no arm — inventory rename, move, flags, copy, link, delete and task inventory have no route; the BunchOfCaps `Update*Inventory` caps are not granted either | no row |
| CreateInventoryItem | `LLClientView.cs:10411` | — | nothing — dropped; creation is covered by the `NewFileAgentInventory` caps route (`caps_policy.rs:59`) | P2.0d7 |
| LinkInventoryItem | `LLClientView.cs:10429` | — | nothing — dropped; no granted caps route and no arm — inventory rename, move, flags, copy, link, delete and task inventory have no route; the BunchOfCaps `Update*Inventory` caps are not granted either | no row |
| FetchInventory | `LLClientView.cs:10444` | — | nothing — dropped; the caps route `FetchInventory2` covers it (`caps_policy.rs:146–151`) | P2.0d7 |
| FetchInventoryDescendents | `LLClientView.cs:10464` | — | nothing — dropped; the caps route `FetchInventoryDescendents2` (`caps_policy.rs:136–138`) | P2.0d7 |
| InventoryDescendents | `LLClientView.cs:11698` | — | nothing — dropped; the caps route `FetchInventoryDescendents2` (`caps_policy.rs:136–138`) | P2.0d7 |
| PurgeInventoryDescendents | `LLClientView.cs:10473` | — | nothing — dropped; no granted caps route and no arm — inventory rename, move, flags, copy, link, delete and task inventory have no route; the BunchOfCaps `Update*Inventory` caps are not granted either | no row |
| UpdateInventoryItem | `LLClientView.cs:10479` | — | nothing — dropped; no granted caps route and no arm — inventory rename, move, flags, copy, link, delete and task inventory have no route; the BunchOfCaps `Update*Inventory` caps are not granted either | no row |
| CopyInventoryItem | `LLClientView.cs:10511` | — | nothing — dropped; no granted caps route and no arm — inventory rename, move, flags, copy, link, delete and task inventory have no route; the BunchOfCaps `Update*Inventory` caps are not granted either | no row |
| MoveInventoryItem | `LLClientView.cs:10525` | — | nothing — dropped; no granted caps route and no arm — inventory rename, move, flags, copy, link, delete and task inventory have no route; the BunchOfCaps `Update*Inventory` caps are not granted either | no row |
| RemoveInventoryItem | `LLClientView.cs:10547` | — | nothing — dropped; no granted caps route and no arm — inventory rename, move, flags, copy, link, delete and task inventory have no route; the BunchOfCaps `Update*Inventory` caps are not granted either | no row |
| RemoveInventoryFolder | `LLClientView.cs:10561` | — | nothing — dropped; no granted caps route and no arm — inventory rename, move, flags, copy, link, delete and task inventory have no route; the BunchOfCaps `Update*Inventory` caps are not granted either | no row |
| RemoveInventoryObjects | `LLClientView.cs:10575` | — | nothing — dropped; no granted caps route and no arm — inventory rename, move, flags, copy, link, delete and task inventory have no route; the BunchOfCaps `Update*Inventory` caps are not granted either | no row |
| RequestTaskInventory | `LLClientView.cs:10592` | — | nothing — dropped; no granted caps route and no arm — inventory rename, move, flags, copy, link, delete and task inventory have no route; the BunchOfCaps `Update*Inventory` caps are not granted either | no row |
| UpdateTaskInventory | `LLClientView.cs:10598` | — | nothing — dropped; no granted caps route and no arm — inventory rename, move, flags, copy, link, delete and task inventory have no route; the BunchOfCaps `Update*Inventory` caps are not granted either | no row |
| RemoveTaskInventory | `LLClientView.cs:10637` | — | nothing — dropped; no granted caps route and no arm — inventory rename, move, flags, copy, link, delete and task inventory have no route; the BunchOfCaps `Update*Inventory` caps are not granted either | no row |
| MoveTaskInventory | `LLClientView.cs:10643` | — | nothing — dropped; no granted caps route and no arm — inventory rename, move, flags, copy, link, delete and task inventory have no route; the BunchOfCaps `Update*Inventory` caps are not granted either | no row |
| RezScript | `LLClientView.cs:10652` | — | nothing — dropped | no row |
| MapLayerRequest | `LLClientView.cs:10688` | — | nothing — dropped; the caps route `MapLayer` is granted (`caps_policy.rs:78`) and answered by `world_map.rs` | P5.55a (Q646) |
| MapBlockRequest | `LLClientView.cs:10693` | `circuit.rs:3891` | does | — |
| MapNameRequest | `LLClientView.cs:10700` | `circuit.rs:3895` | does | — |
| TeleportLandmarkRequest | `LLClientView.cs:10709` | — | nothing — dropped; the landmark leg is P4.G9.8e's frame-reachable door (TODO); a zero landmark id is home teleport (`OnTeleportHomeRequest`, 10745–10749) — also dead; the grid-side landmark leg is in `teleport.rs:203–234` | P4.G9.8e (Q482e) |
| TeleportCancel | `LLClientView.cs:10757` | — | nothing — dropped; `OnTeleportCancel` (10757–10760) | no row |
| TeleportLocationRequest | `LLClientView.cs:10776` | `circuit.rs:3468` | does | — |
| ParcelInfoRequest | `LLClientView.cs:10828` | `circuit.rs:3586` | does — the arm posts `SceneCall::ParcelInfoRequest` | — |
| ParcelDivide | `LLClientView.cs:10883` | `circuit.rs:3497` | does — the arm posts `SceneCall::ParcelDivide` | P5.2 |
| ParcelJoin | `LLClientView.cs:10892` | `circuit.rs:3516` | does — the arm posts `SceneCall::ParcelJoin` | P5.3 |
| ParcelPropertiesUpdate | `LLClientView.cs:10901` | `circuit.rs:3472` | does — the arm posts `SceneCall::ParcelPropertiesUpdate` | P5.1a |
| ParcelSelectObjects | `LLClientView.cs:10935` | `circuit.rs:3709` | does — the arm posts `SceneCall::ParcelSelectObjects` | — |
| ParcelObjectOwnersRequest | `LLClientView.cs:10951` | `circuit.rs:3767` | does — the arm posts `SceneCall::ParcelObjectOwners` | — |
| ParcelGodForceOwner | `LLClientView.cs:10957` | `circuit.rs:3732` | does — the arm posts `SceneCall::ParcelGodForceOwner` | — |
| ParcelRelease | `LLClientView.cs:10963` | `circuit.rs:3622` | does — the arm posts `SceneCall::ParcelRelease` | — |
| ParcelReclaim | `LLClientView.cs:10969` | `circuit.rs:3634` | does — the arm posts `SceneCall::ParcelReclaim` | — |
| ParcelReturnObjects | `LLClientView.cs:10975` | `circuit.rs:3597` | does — the arm posts `SceneCall::ParcelReturnObjects` | — |
| ParcelSetOtherCleanTime | `LLClientView.cs:10992` | `circuit.rs:3559` | does — the arm posts `SceneCall::ParcelSetOtherCleanTime` | — |
| ParcelDeedToGroup | `LLClientView.cs:12126` | `circuit.rs:3646` | does — the arm posts `SceneCall::ParcelDeedToGroup` | P5.6 |
| LandStatRequest | `LLClientView.cs:11000` | — | nothing — dropped | P5.21 (Q742) |
| ParcelDwellRequest | `LLClientView.cs:11006` | `circuit.rs:3571` | does — the arm posts `SceneCall::ParcelDwellRequest` | — |
| EstateOwnerMessage | `LLClientView.cs:11017` | `circuit.rs:4713` | partly — 15 of the pin's 24 cases; see the estate table | P5.19 (Q726), P5.21 (Q742), P5.16d (Q720) |
| EstateCovenantRequest | `LLClientView.cs:11358` | `circuit.rs:4899` | does — the arm posts `SceneCall::EstateCovenantRequest` | — |
| RequestGodlikePowers | `LLClientView.cs:11368` | — | nothing — dropped; `staff.rs:70–86` defers the toggle to a GodController row that does not exist; `main.rs:19131` at the merged tip (`19104` at `a242fe86e4`): 'that packet is not ported' | no row |
| GodKickUser | `LLClientView.cs:11417` | — | nothing — dropped; god and admin family | no row |
| MoneyBalanceRequest | `LLClientView.cs:11426` | `circuit.rs:4674` | does — the arm posts `SceneCall::MoneyBalance` | — |
| EconomyDataRequest | `LLClientView.cs:11432` | `circuit.rs:4669` | does — the arm posts `SceneCall::EconomyDataRequest` | — |
| RequestPayPrice | `LLClientView.cs:11437` | `circuit.rs:4691` | does — the arm posts `SceneCall::RequestPayPrice` | — |
| ObjectSaleInfo | `LLClientView.cs:11443` | `circuit.rs:4159` | does — the arm posts `SceneCall::ObjectSaleInfo` | — |
| ObjectBuy | `LLClientView.cs:11460` | `circuit.rs:4172` | does — the arm posts `SceneCall::ObjectBuy` | — |
| GetScriptRunning | `LLClientView.cs:11482` | — | nothing — dropped; viewer script control — branch `feat/q846-viewer-script-control` is in flight with no row; script events do go out as `AvatarPacket::ScriptControlChange`/`ScriptQuestion` | no row |
| SetScriptRunning | `LLClientView.cs:11488` | — | nothing — dropped; viewer script control — branch `feat/q846-viewer-script-control` is in flight with no row; script events do go out as `AvatarPacket::ScriptControlChange`/`ScriptQuestion` | no row |
| ScriptReset | `LLClientView.cs:11494` | — | nothing — dropped; viewer script control — branch `feat/q846-viewer-script-control` is in flight with no row; script events do go out as `AvatarPacket::ScriptControlChange`/`ScriptQuestion` | no row |
| ActivateGestures | `LLClientView.cs:11504` | — | nothing — dropped; gesture layer | no row |
| DeactivateGestures | `LLClientView.cs:11520` | — | nothing — dropped; gesture layer | no row |
| ObjectOwner | `LLClientView.cs:11536` | `circuit.rs:4613` | does — the arm posts `SceneCall::ObjectOwner` | — |
| ViewerStats | `LLClientView.cs:11563` | — | nothing — dropped; parity: the pin's handler is a TODO under `unimplemented handlers` (11563–11566) | — |
| UseCircuitCode | `LLClientView.cs:11657` | `circuit.rs:3248` | does | — |
| CreateNewOutfitAttachments | `LLClientView.cs:11671` | — | nothing — dropped | P2.13g (names it) |
| DirFindQuery | `LLClientView.cs:11720` | — | nothing — dropped | P6.19, P6.24 |
| DirPlacesQuery | `LLClientView.cs:11706` | — | nothing — dropped | P6.22 |
| DirClassifiedQuery | `LLClientView.cs:11751` | — | nothing — dropped | P6.24 |
| DirLandQuery | `LLClientView.cs:11731` | — | nothing — dropped | P6.23a |
| DirPopularQuery | `LLClientView.cs:11743` | — | nothing — dropped | P6.23a |
| EventInfoRequest | `LLClientView.cs:11763` | — | nothing — dropped | P6.25 |
| OfferCallingCard | `LLClientView.cs:11773` | — | nothing — dropped; the friendship and calling-card family; the grid-side friends service is done, the HG region friends module is P1.14d2 (Q37d2, TODO) | no row |
| AcceptCallingCard | `LLClientView.cs:11781` | — | nothing — dropped; the friendship and calling-card family; the grid-side friends service is done, the HG region friends module is P1.14d2 (Q37d2, TODO) | no row |
| DeclineCallingCard | `LLClientView.cs:11795` | — | nothing — dropped; the friendship and calling-card family; the grid-side friends service is done, the HG region friends module is P1.14d2 (Q37d2, TODO) | no row |
| ActivateGroup | `LLClientView.cs:11806` | — | nothing — dropped | P5.24a (Q758) |
| GroupTitlesRequest | `LLClientView.cs:11846` | — | nothing — dropped | P5.24a (Q758) |
| GroupProfileRequest | `LLClientView.cs:11881` | — | nothing — dropped | P5.24a (Q758) |
| GroupMembersRequest | `LLClientView.cs:11941` | — | nothing — dropped | P5.24b (Q762) |
| GroupRoleDataRequest | `LLClientView.cs:11987` | — | nothing — dropped | P5.25 (Q763) |
| GroupRoleMembersRequest | `LLClientView.cs:12024` | — | nothing — dropped | P5.25 (Q763) |
| CreateGroupRequest | `LLClientView.cs:12070` | — | nothing — dropped | P5.24c (Q759) |
| UpdateGroupInfo | `LLClientView.cs:12088` | — | nothing — dropped | P5.24c (Q759) |
| SetGroupAcceptNotices | `LLClientView.cs:12105` | — | nothing — dropped | P5.24c (Q759) |
| GroupTitleUpdate | `LLClientView.cs:12117` | — | nothing — dropped | P5.24a (Q758) |
| GroupNoticesListRequest | `LLClientView.cs:12135` | — | nothing — dropped | P5.28 (Q767) |
| GroupNoticeRequest | `LLClientView.cs:12169` | — | nothing — dropped | P5.28 (Q767) |
| GroupRoleUpdate | `LLClientView.cs:12178` | — | nothing — dropped | P5.25 (Q763) |
| GroupRoleChanges | `LLClientView.cs:12198` | — | nothing — dropped | P5.25 (Q763) |
| JoinGroupRequest | `LLClientView.cs:12215` | — | nothing — dropped | P5.27 (Q761) |
| LeaveGroupRequest | `LLClientView.cs:12224` | — | nothing — dropped | P5.27 (Q761) |
| EjectGroupMemberRequest | `LLClientView.cs:12233` | — | nothing — dropped | P5.27 (Q761) |
| InviteGroupRequest | `LLClientView.cs:12247` | — | nothing — dropped | P5.26 (Q760) |
| GroupAccountDetailsRequest | `LLClientView.cs:11827` | — | nothing — dropped; group finances | no row |
| GroupAccountSummaryRequest | `LLClientView.cs:11833` | — | nothing — dropped; group finances | no row |
| GroupAccountTransactionsRequest | `LLClientView.cs:11839` | — | nothing — dropped; group finances | no row |
| GroupActiveProposalsRequest | `LLClientView.cs:11821` | — | nothing — dropped; group proposals and votes | no row |
| GroupVoteHistoryRequest | `LLClientView.cs:11815` | — | nothing — dropped; group proposals and votes | no row |
| StartLure | `LLClientView.cs:12264` | — | nothing — dropped; lures (12264–12278) | no row |
| TeleportLureRequest | `LLClientView.cs:12280` | — | nothing — dropped; lures (12280–12287) | no row |
| ClassifiedInfoRequest | `LLClientView.cs:12289` | — | nothing — dropped | P6.25 |
| ClassifiedInfoUpdate | `LLClientView.cs:12297` | — | nothing — dropped; classifieds management | no row |
| ClassifiedDelete | `LLClientView.cs:12323` | — | nothing — dropped; classifieds management | no row |
| ClassifiedGodDelete | `LLClientView.cs:12331` | — | nothing — dropped; classifieds management | no row |
| EventGodDelete | `LLClientView.cs:12340` | — | nothing — dropped; event management | no row |
| EventNotificationAddRequest | `LLClientView.cs:12353` | — | nothing — dropped; event notifications | no row |
| EventNotificationRemoveRequest | `LLClientView.cs:12359` | — | nothing — dropped; event notifications | no row |
| RetrieveInstantMessages | `LLClientView.cs:12365` | — | nothing — dropped; offline-IM retrieval is not ported | P6.31, P6.34 |
| PickDelete | `LLClientView.cs:12371` | — | nothing — dropped; picks management | no row |
| PickGodDelete | `LLClientView.cs:12377` | — | nothing — dropped; picks management | no row |
| PickInfoUpdate | `LLClientView.cs:12386` | — | nothing — dropped; picks management | no row |
| AvatarNotesUpdate | `LLClientView.cs:12408` | — | nothing — dropped; profile notes and interests | no row |
| AvatarInterestsUpdate | `LLClientView.cs:12416` | — | nothing — dropped; profile notes and interests | no row |
| GrantUserRights | `LLClientView.cs:12427` | — | nothing — dropped; god and admin family | no row |
| PlacesQuery | `LLClientView.cs:12465` | — | nothing — dropped | P6.22 |
| UserReport | `LLClientView.cs:11623` | — | nothing — dropped; abuse report | no row |
| FindAgent | `LLClientView.cs:9183` | — | nothing — dropped; legacy agent search — the directory route is P6.19 | no row |
| TrackAgent | `LLClientView.cs:9189` | — | nothing — dropped; legacy camera tracking (9189–9195) | no row |
| GodUpdateRegionInfo | `LLClientView.cs:11380` | — | nothing — dropped; god and admin family | no row |
| GodlikeMessage | `LLClientView.cs:11402` | — | nothing — dropped; god and admin family — `staff.rs:70–86` defers to a row that does not exist | no row |
| StateSave | `LLClientView.cs:11411` | — | nothing — dropped; legacy edit undo/state family | no row |
| RevokePermissions | `LLClientView.cs:12438` | — | nothing — dropped; god and admin family | no row |
| FreezeUser | `LLClientView.cs:8922` | `circuit.rs:3781` | does — the arm posts `SceneCall::ParcelFreeze` | — |
| EjectUser | `LLClientView.cs:8934` | `circuit.rs:3797` | does — the arm posts `SceneCall::ParcelEject` | — |
| ParcelBuyPass | `LLClientView.cs:8946` | `circuit.rs:3849` | does — the arm posts `SceneCall::ParcelBuyPass` | — |
| ParcelGodMarkAsContent | `LLClientView.cs:8911` | `circuit.rs:3754` | does — the arm posts `SceneCall::ParcelGodMark` | — |
| SimWideDeletes | `LLClientView.cs:11395` | — | nothing — dropped; wide-delete flags (11395–11401) | no row |
| SendPostcard | `LLClientView.cs:11640` | — | nothing — dropped | no row |
| ChangeInventoryItemFlags | `LLClientView.cs:11647` | — | nothing — dropped; no granted caps route and no arm — inventory rename, move, flags, copy, link, delete and task inventory have no route; the BunchOfCaps `Update*Inventory` caps are not granted either | no row |
