# Q852 — caps, send packets and events

Three tables: the caps the pin's client-stack modules register (77 names, one row each), the pin's `public void Send*` surface — 112 names in the table below, of which 109 are packet names and three are artifacts of the extraction that name no packet — and the event-queue event names. Ferroan line numbers are at `a242fe86e4`; pin line numbers at `7dbaf74dd6`. The legend and the gaps-with-no-row list are in [Q852.md](Q852.md).

## The caps

| Cap | Pin registration | Ferroan | Row |
|---|---|---|---|
| `SEED` | `BunchOfCaps.cs:179` | seeded by `caps.rs` `seed()`; the flag words ObjectAnimation, EnvironmentSettings, ExtEnvironment, VTPBR, VETPBR and ModifyMaterialParams are read at `caps.rs:192–259` | P2.0b DONE; flags P5.80d (Q569d) TODO — code on main (lag) |
| `GetObjectPhysicsData` | `BunchOfCaps.cs:192` | not granted | no row |
| `GetObjectCost` | `BunchOfCaps.cs:195` | not granted | no row |
| `ResourceCostSelected` | `BunchOfCaps.cs:198` | not granted | no row |
| `HomeLocation` | `BunchOfCaps.cs:203` | not granted | no row |
| `GroupMemberData` | `BunchOfCaps.cs:209` | not granted | P5.24b (Q762) |
| `GroupAPIv1` | `BunchOfCaps.cs:215` | not granted | P5.27b (Q764) |
| `LandResources` | `BunchOfCaps.cs:221` | not granted | no row |
| `AttachmentResources` | `BunchOfCaps.cs:227` | not granted | no row |
| `DispatchRegionInfo` | `BunchOfCaps.cs:231` | granted `caps_policy.rs:70` | P5.13a (Q616a) DONE |
| `NewFileAgentInventory` | `BunchOfCaps.cs:244` | granted `caps_policy.rs:59`; answered by `fetch_caps.rs` | P2.0d7 DONE |
| `UpdateNotecardAgentInventory` | `BunchOfCaps.cs:253` | not granted | no row |
| `UpdateNotecardTaskInventory` | `BunchOfCaps.cs:254` | not granted | no row |
| `UpdateAnimSetAgentInventory` | `BunchOfCaps.cs:257` | not granted | no row |
| `UpdateScriptAgent` | `BunchOfCaps.cs:261` | not granted | no row |
| `UpdateScriptAgentInventory` | `BunchOfCaps.cs:262` | not granted | no row |
| `UpdateSettingsAgentInventory` | `BunchOfCaps.cs:265` | not granted | no row |
| `UpdateMaterialAgentInventory` | `BunchOfCaps.cs:269` | not granted | no row |
| `UpdateGestureAgentInventory` | `BunchOfCaps.cs:273` | not granted | no row |
| `SetScriptEngine` | `BunchOfCaps.cs:286` | not granted | no row |
| `CopyInventoryFromNotecard` | `BunchOfCaps.cs:290` | not granted | no row |
| `CreateInventoryCategory` | `BunchOfCaps.cs:293` | granted `caps_policy.rs:97`; answered by `fetch_caps.rs:504` over `inventory_category_caps.rs` | P5.117 (Q911) |
| `GetDisplayNames` | `BunchOfCaps.cs:308` | not granted | no row |
| `GetExperiences` | `ExperienceModule.cs:133` | granted `experience_caps.rs:388–393` via `caps_policy.rs:89` | P5.51b (Q643) — row shows TODO; grant on main (lag) |
| `GetAdminExperiences` | `ExperienceModule.cs:134` | granted (as above) | P5.51b (Q643) |
| `GetCreatorExperiences` | `ExperienceModule.cs:135` | granted (as above) | P5.51b (Q643) |
| `AgentExperiences` | `ExperienceModule.cs:141` | not granted | P5.51c (Q669) |
| `GetExperienceInfo` | `ExperienceModule.cs:146` | granted (as above) | P5.51b (Q643) |
| `IsExperienceAdmin` | `ExperienceModule.cs:147` | granted (as above) | P5.51b (Q643) |
| `IsExperienceContributor` | `ExperienceModule.cs:148` | granted (as above) | P5.51b (Q643) |
| `RegionExperiences` | `ExperienceModule.cs:149` | granted (as above) | P5.51b (Q643) |
| `UpdateExperience` | `ExperienceModule.cs:150` | not granted | P5.51c (Q669) |
| `GetMetadata` | `ExperienceModule.cs:151` | not granted | P5.51c (Q669) |
| `GroupExperiences` | `ExperienceModule.cs:152` | granted (as above) | P5.51b (Q643) |
| `FindExperienceByName` | `ExperienceModule.cs:153` | granted (as above) | P5.51b (Q643) |
| `ExperienceQuery` | `ExperienceModule.cs:154` | granted (as above) | P5.51b (Q643) |
| `ExperiencePreferences` | `ExperienceModule.cs:161` | granted (as above) | P5.52 (Q644) — row shows TODO; grant on main (lag) |
| `InventoryAPIv3` | `AISv3Module.cs:173` | not granted | no row |
| `LibraryAPIv3` | `AISv3Module.cs:189` | not granted | no row |
| `UpdateAvatarAppearance` | `ServerSideBakingModule.cs:64, 355` | not granted | no row (adjacent P2.3c1, Q51 DONE) |
| `ObjectAdd` | `ObjectCaps/ObjectAdd.cs:89` | not granted; the UDP `ObjectAdd` arm is wired | P2.8a, P2.13a (name it) |
| `UploadObjectAsset` | `ObjectCaps/UploadObjectAssetModule.cs:89` | not granted; uploads run over HTTP (`fetch_caps.rs`; R3/R17) | R3, R17 |
| `EventQueueGet` | `EventQueue/EventQueueGetModule.cs:398` | inserted into the seed when the client asks (`caps.rs`) | P2.0b DONE |
| `MapLayer` | `WorldMapModule.cs:272` | granted `caps_policy.rs:78`; answered by `world_map.rs` | P5.55a (Q646) — row TODO; docs/found/Q646.md records the divergence |
| `RemoteParcelRequest` | `LandManagementModule.cs:2085` | granted `caps_policy.rs:65` | P5.11a (Q701a) DONE |
| `ParcelPropertiesUpdate` | `LandManagementModule.cs:2087` | granted `caps_policy.rs:66` | P5.11 family |
| `RenderMaterials` | `MaterialsModule.cs:232` | not granted | P2.5d |
| `ModifyMaterialParams` | `MaterialsModule.cs:238` | not granted as a cap; the seed flag word is handled (`caps.rs:192–238`) | P2.5d |
| `ProvisionVoiceAccountRequest` | `VivoxVoiceModule.cs:422; FreeSwitchVoiceModule.cs:281` | not granted | P6.12 family (voice) |
| `ParcelVoiceInfoRequest` | `VivoxVoiceModule.cs:428; FreeSwitchVoiceModule.cs:287` | not granted | P6.12 family (voice) |
| `CustomMenuAction` | `DynamicMenuModule.cs:214` | not granted | no row |
| `EnvironmentSettings` | `EnvironmentModule.cs:357` | granted `environment_caps.rs:164–169` via `caps_policy.rs:100` | P5.80f (Q569f) — merged at HEAD; row shows TODO (lag) |
| `ExtEnvironment` | `EnvironmentModule.cs:364` | granted (as above) | P5.80f (Q569f) |
| `ObjectMedia` | `MoapModule.cs:107` | granted `object_media.rs:182–187` via `caps_policy.rs:82` | P5.70a (Q609) DONE |
| `ObjectMediaNavigate` | `MoapModule.cs:113` | granted (as above) | P5.70a (Q609) DONE |
| `SimConsoleAsync` | `RegionConsoleModule.cs:94` | not granted | no row |
| `ServerReleaseNotes` | `ServerReleaseNotesModule.cs:119` | not granted | no row |
| `MeshUploadFlag` | `MeshUploadFlagModule.cs:111` | not granted | no row |
| `SetDisplayName` | `DisplayNameModule.cs:110` | not granted | no row |
| `AvatarPickerSearch` | `AvatarPickerSearchModule.cs:118, 124` | not granted | P6.27 |
| `EstateAccess` | `EstateAccess.cs:129` | granted `caps_policy.rs:111–117` | P5.13d (Q718) — row shows TODO; grant on main (lag) |
| `EstateChangeInfo` | `EstateChangeInfo.cs:125` | granted `caps_policy.rs:132–135` | P5.13 family (Q616) |
| `UploadBakedTexture` | `UploadBakedTextureModule.cs:101, 109` | granted `caps_policy.rs:155–159` and `viewer_bakes.rs:884` | P2.3c1 (Q51) DONE |
| `FetchInventoryDescendents2` | `WebFetchInvDescModule.cs:339–348` | granted `caps_policy.rs:136–138` | P2.0d7 DONE |
| `GetTexture` | `GetAssetsModule.cs:341–387` | granted `caps_policy.rs:161–173` | P2.0d7 DONE |
| `GetMesh` | `GetAssetsModule.cs:341–387` | granted `caps_policy.rs:175` | P2.0d7 DONE |
| `GetMesh2` | `GetAssetsModule.cs:341–387` | granted `caps_policy.rs:176` | P2.0d7 DONE |
| `ViewerAsset` | `GetAssetsModule.cs:341–387` | granted `caps_policy.rs:177` | P2.0d7 DONE |
| `FetchInventory2` | `FetchInventory2Module.cs:134–173` | granted `caps_policy.rs:146–148` | P2.0d7 DONE |
| `FetchLib2` | `FetchInventory2Module.cs:134–173` | granted `caps_policy.rs:149–150` | P2.0d7 DONE |
| `FetchLibDescendents2` | `FetchLibDescModule.cs:286` | granted `caps_policy.rs:140–142` | P2.0d7 DONE |
| `SimulatorFeatures` | `SimulatorFeaturesModule.cs:234` | not granted | P6.47, P5.55b |
| `LSLSyntax` | `SimulatorFeaturesModule.cs:243` | not granted | P6.47 |
| `AgentPreferences` | `AgentPreferencesModule.cs:92` | not granted | no row |
| `UpdateAgentLanguage` | `AgentPreferencesModule.cs:97` | not granted | no row |
| `UpdateAgentInformation` | `AgentPreferencesModule.cs:102` | not granted | no row |
| `UntrustedSimulatorMessage` | `GodsModule.cs:103` | not granted | no row |

## Send packets

| Packet | Pin send method | Ferroan send site | Verdict | Row |
|---|---|---|---|---|
| AcceptCallingCard | `SendAcceptCallingCard` (LLClientView.cs:4145) | — | nothing — dropped | no row |
| AgentAlertMessage | `SendAgentAlertMessage` (LLClientView.cs:3232) | `entity_feed.rs` `AvatarPacket::AgentAlert` | does | — |
| AgentCachedTextureResponse | `SendCachedTextureResponse` (LLClientView.cs:12595) | `viewer_bakes.rs` | does | — |
| AgentDataUpdate | `SendAgentDataUpdate` (LLClientView.cs:3162) | `circuit.rs:2977` replies in place | does | — |
| AgentDropGroup | `SendAgentDropGroup` (LLClientView.cs:4347) | — | nothing — dropped | group family rows (P5.24a–P5.28b, TODO) |
| AgentGroupDataUpdate | `SendAgentGroupDataUpdate` (LLClientView.cs:4216) | — | nothing — dropped | no row |
| AgentWearablesUpdate | `SendWearables` (LLClientView.cs:4552) | `viewer_bakes.rs` | does | — |
| AlertMessage | `SendAlertMessage` (LLClientView.cs:3186) | `entity_feed.rs` `AvatarPacket::Alert` | does | — |
| AssetUploadComplete | `SendAssetUploadCompleteMessage` (LLClientView.cs:6037) | `entity_feed.rs` `AvatarPacket::AssetUploadComplete` | does; encoder coverage only, and no production door opens it — the completion is written by `SendCompleteMessage` and the receiving half that would trigger an upload is Q931's and is not built | P5.121 (Q931) |
| AttachedSound | `SendPlayAttachedSound` (LLClientView.cs:3306) | `entity_feed.rs` `AvatarPacket::AttachedSound` | does | — |
| AttachedSoundGainChange | `SendAttachedSoundGainChange` (LLClientView.cs:3341) | `entity_feed.rs` `AvatarPacket::AttachedSoundGainChange` | does | — |
| AvatarClassifiedReply | `SendAvatarClassifiedReply` (LLClientView.cs:4289) | — | nothing — dropped | P6.25 (profile family) |
| AvatarInterestsReply | `SendAvatarInterestsReply` (LLClientView.cs:13422) | — | nothing — dropped | no row |
| AvatarNotesReply | `SendAvatarNotesReply` (LLClientView.cs:4360) | — | nothing — dropped | P6.25 (profile family) |
| AvatarPicksReply | `SendAvatarPicksReply` (LLClientView.cs:4374) | — | nothing — dropped | P6.25 (profile family) |
| AvatarPropertiesReply | `SendAvatarProperties` (LLClientView.cs:3380) | — | nothing — dropped | no row |
| AvatarSitResponse | `SendSitResponse` (LLClientView.cs:3498) | `entity_feed.rs` `AvatarPacket::SitResponse` | does | — |
| BulkUpdateInventory | `SendBulkUpdateInventoryFolder`, `SendBulkUpdateInventoryFolderRecursive` | `AvatarPacket::BulkUpdate` (Q683) and the `inventory-give` event (Q625) | does | Q625, Q683 |
| CameraConstraint | `SendCameraConstraint` (LLClientView.cs:6964) | `entity_feed.rs` `AvatarPacket::CameraConstraint` | does | — |
| ChangeUserRights | `SendChangeUserRights` (LLClientView.cs:13438) | — | nothing — dropped | no row |
| ClassifiedInfoReply | `SendClassifiedInfoReply` (LLClientView.cs:4314) | — | nothing — dropped | P6.25 |
| ClearFollowCamProperties | `SendClearFollowCamProperties` (LLClientView.cs:13123) | `entity_feed.rs` `AvatarPacket::ClearFollowCamProperties` | does | — |
| ConfirmXfer | `SendConfirmXfer` (LLClientView.cs:6059) | never sent; the receive arm exists (`circuit.rs:4966`) | nothing — dropped | P5.18j (Q735) |
| CreateGroupReply | `SendCreateGroupReply` (LLClientView.cs:4469) | — | nothing — dropped | P5.24c (Q759) |
| DeclineCallingCard | `SendDeclineCallingCard` (LLClientView.cs:4158) | — | nothing — dropped | no row |
| DirClassifiedReply | `SendDirClassifiedReply` (LLClientView.cs:4031) | — | nothing — dropped | P6.24 |
| DirEventsReply | `SendDirEventsReply` (LLClientView.cs:3979) | — | nothing — dropped | P6.24 |
| DirGroupsReply | `SendDirGroupsReply` (LLClientView.cs:4008) | — | nothing — dropped | P6.20 |
| DirLandReply | `SendDirLandReply` (LLClientView.cs:4059) | — | nothing — dropped | P6.23a |
| DirPeopleReply | `SendDirPeopleReply` (LLClientView.cs:3945) | — | nothing — dropped | P6.19 |
| DirPlacesReply | `SendDirPlacesReply` (LLClientView.cs:3884) | — | nothing — dropped | P6.22 |
| DirPopularReply | `SendDirPopularReply` (LLClientView.cs:4084) | — | nothing — dropped | P6.23a |
| EconomyData | `SendEconomyData` (LLClientView.cs:3062) | `entity_feed.rs` `AvatarPacket::EconomyData` | does | — |
| EjectGroupMemberReply | `SendEjectGroupMemberReply` (LLClientView.cs:4264) | — | nothing — dropped | P5.27 (Q761) |
| EstateCovenantReply | `SendEstateCovenantInformation` (LLClientView.cs:6679) | `entity_feed.rs` `AvatarPacket::EstateCovenantReply` | does | — |
| EstateOwnerMessage | `SendDetailedEstateData` (LLClientView.cs:6691), `SendEstateExperiences` (LLClientView.cs:6567), `SendEstateList` (LLClientView.cs:6501) | `entity_feed.rs` `AvatarPacket::EstateOwnerMessage` | does | — |
| EventInfoReply | `SendEventInfoReply` (LLClientView.cs:4107) | — | nothing — dropped | P6.25 |
| FetchInventoryReply | `SendInventoryItemDetails` (LLClientView.cs:2623) | — | nothing — dropped | P2.0d7 |
| FindAgent | `SendFindAgent` (LLClientView.cs:3480) | — | nothing — dropped | no row |
| ForceObjectSelect | `SendForceClientSelectObjects` (LLClientView.cs:6920) | `entity_feed.rs` `AvatarPacket::ForceObjectSelect` | does | — |
| GenericMessage | `SendEmpytMuteList` (LLClientView.cs:4492), `SendGenericMessageForExperience` (LLClientView.cs:1410) | `entity_feed.rs` `AvatarPacket::GenericMessage` | does | — |
| GrantGodlikePowers | `SendAdminResponse` (LLClientView.cs:3514) | — | nothing — dropped | no row |
| GroupAccountDetailsReply | `SendGroupAccountingDetails` (LLClientView.cs:1613) | — | nothing — dropped | no row |
| GroupAccountSummaryReply | `SendGroupAccountingSummary` (LLClientView.cs:1636) | — | nothing — dropped | no row |
| GroupAccountTransactionsReply | `SendGroupTransactionsSummaryDetails` (LLClientView.cs:1669) | — | nothing — dropped | no row |
| GroupActiveProposalItemReply | `SendGroupActiveProposals` (LLClientView.cs:1496) | — | nothing — dropped | no row |
| GroupVoteHistoryItemReply | `SendGroupVoteHistory` (LLClientView.cs:1552) | — | nothing — dropped | no row |
| HealthMessage | `SendHealth` (LLClientView.cs:3439) | `entity_feed.rs` `AvatarPacket::Health` | does | — |
| Image | `SendImageNextPart` (LLClientView.cs:6093) | — | nothing — dropped | no row |
| ImageData | `SendImageFirstPart` (LLClientView.cs:6077) | — | nothing — dropped | no row |
| ImageNotInDatabase | `SendImageNotFound` (LLClientView.cs:6103) | — | nothing — dropped | no row |
| InitiateDownload | `SendInitiateDownload` (LLClientView.cs:6068) | `entity_feed.rs` `AvatarPacket::InitiateDownload` | does | — |
| InventoryDescendents | `SendInventoryFolderDetails` (LLClientView.cs:2432) | — | nothing — dropped | P2.0d7 |
| JoinGroupReply | `SendJoinGroupReply` (LLClientView.cs:4250) | — | nothing — dropped | P5.27 (Q761) |
| KillObject | `SendKillObject` (LLClientView.cs:2374) | `entity_feed.rs` `AvatarPacket::Kill` | does | — |
| LandStatReply | `SendLandStatReply` (LLClientView.cs:3611) | — | nothing — dropped | P5.21 (Q742) |
| LayerData | `SendWindData` (LLClientView.cs:1900), called per client from `WindModule.WindUpdate` (`WindModule.cs:674`) | `wind.rs` `wind_update` (the version-deduped cache over `compress::wind_layer_data`) → `frame.rs` `send_wind`, on the frame's own tick → `circuit.rs` `take_wind`, which `drain_wind` sends reliable and zero-coded | does | P5.81 (Q570) DONE (#638) |
| LeaveGroupReply | `SendLeaveGroupReply` (LLClientView.cs:4275) | — | nothing — dropped | P5.27 (Q761) |
| LoadURL | `SendLoadURL` (LLClientView.cs:3246) | — | nothing — dropped | P4.F3.4 (Q367) |
| MoneyBalanceReply | `SendMoneyBalance` (LLClientView.cs:2320) | `entity_feed.rs` `AvatarPacket::MoneyBalanceReply` | does | — |
| MuteListUpdate | `SendMuteListUpdate` (LLClientView.cs:4507) | — | nothing — dropped | P6.35a |
| ObjectAnimation | `SendObjectAnimations` (LLClientView.cs:4734) | `task_batch.rs:295–324` | does | — |
| ObjectProperties | `SendSelectedPartsProprieties` (LLClientView.cs:3533) | `task_batch.rs:472` | does | — |
| ObjectUpdate | `SendPartFullUpdate` (LLClientView.cs:5821) | `entity_feed.rs` `AvatarPacket::Full` | does | — |
| OfferCallingCard | `SendOfferCallingCard` (LLClientView.cs:4133) | — | nothing — dropped | no row |
| OfflineNotification | `SendAgentOffline` (LLClientView.cs:3464) | — | nothing — dropped | no row |
| OnlineNotification | `SendAgentOnline` (LLClientView.cs:3446) | — | nothing — dropped | no row |
| Out | `SendShutdownConnectionNotice` (LLClientView.cs:6113) | — not a packet: an extraction artifact (the `status.rs`/`xml.rs` hits are a variable name) | — | — |
| Outgoing | `SendEntityUpdate` (LLClientView.cs:4900), `SendObjectPropertiesFamilyData` (LLClientView.cs:6172) | — not a packet: the hand-built-wrapper artifact of the extraction | — | — |
| ParcelAccessListReply | `SendLandAccessListData` (LLClientView.cs:6895) | `entity_feed.rs` `AvatarPacket::AccessListReply` | does | — |
| ParcelDwellReply | `SendParcelDwellReply` (LLClientView.cs:4437) | `entity_feed.rs` `AvatarPacket::ParcelDwellReply` | does | — |
| ParcelInfoReply | `SendParcelInfo` (LLClientView.cs:3836) | `entity_feed.rs` `AvatarPacket::ParcelInfoReply` | does | — |
| ParcelMediaCommandMessage | `SendParcelMediaCommand` (LLClientView.cs:13071) | `entity_feed.rs` `AvatarPacket::ParcelMediaCommandMessage` | does | — |
| ParcelMediaUpdate | `SendParcelMediaUpdate` (LLClientView.cs:13081) | `entity_feed.rs` `AvatarPacket::ParcelMediaUpdate` | does | — |
| ParcelObjectOwnersReply | `SendLandObjectOwners` (LLClientView.cs:6975) | `entity_feed.rs` `AvatarPacket::ParcelObjectOwners` | does | — |
| ParcelOverlay | `SendLandParcelOverlay` (LLClientView.cs:6748) | `crates/ferroan-region/src/main.rs:2409` | does | — |
| PayPriceReply | `SendPayPrice` (LLClientView.cs:2339) | `entity_feed.rs` `AvatarPacket::PayPriceReply` | does | — |
| PickInfoReply | `SendPickInfoReply` (LLClientView.cs:4520) | — | nothing — dropped | P6.25 (profile family) |
| PlacesReply | `SendPlacesReply` (LLClientView.cs:13510) | — | nothing — dropped | P6.22 |
| PreloadSound | `SendPreLoadSound` (LLClientView.cs:3291) | `entity_feed.rs` `AvatarPacket::PreloadSound` | does | — |
| RebakeAvatarTextures | `SendRebakeAvatarTextures` (LLClientView.cs:13401) | — | nothing — dropped | no row |
| RegionIDAndHandleReply | `SendRegionHandle` (LLClientView.cs:3828) | — | nothing — dropped | no row |
| RegionInfo | `SendRegionInfoToEstateMenu` (LLClientView.cs:6635) | `entity_feed.rs` `AvatarPacket::RegionInfo` | does | — |
| RemoveInventoryItem | `SendRemoveInventoryItem` (LLClientView.cs:2920) | `entity_feed.rs` `AvatarPacket::RemoveInventoryItem` | does | — |
| RequestXfer | `SendXferRequest` (LLClientView.cs:6047) | `xfer_upload.rs` | does | — |
| ScriptControlChange | `SendTakeControls` (LLClientView.cs:2948) | `entity_feed.rs` `AvatarPacket::ScriptControlChange` | does | — |
| ScriptDialog | `SendDialog` (LLClientView.cs:3259), `SendTextBoxRequest` (LLClientView.cs:13455) | — | nothing — dropped | P4.F3.4 (Q367) |
| ScriptQuestion | `SendScriptQuestion` (LLClientView.cs:12481) | `entity_feed.rs` `AvatarPacket::ScriptQuestion` | does | — |
| ScriptRunningReply | `SendScriptRunningReply` (LLClientView.cs:3694) | — | nothing — dropped | no row |
| ScriptTeleportRequest | `SendScriptTeleportRequest` (LLClientView.cs:3871) | — | nothing — dropped | no row |
| SendAbortXfer | `SendAbortXferPacket` (LLClientView.cs:3047) | `xfer_upload.rs` (packet `AbortXfer`) | does | — |
| SendLogout | `SendLogoutPacket` (LLClientView.cs:3414) | `circuit.rs:4930` (packet `LogoutReply`) | does | — |
| SendUDP | `SendAgentTerseUpdate` (LLClientView.cs:13486), `SendAnimations` (LLClientView.cs:4666), `SendAppearance` (LLClientView.cs:4596), `SendAvatarPickerReply` (LLClientView.cs:3096), `SendChatMessage` (LLClientView.cs:1115), `SendCoarseLocationUpdate` (LLClientView.cs:4831), `SendEntityFullUpdateImmediate` (LLClientView.cs:4766), `SendEntityTerseUpdateImmediate`, `SendGenericMessage` (LLClientView.cs:1265), `SendInstantMessage` (LLClientView.cs:1167), `SendLayerData` (LLClientView.cs:1792), `SendMapBlock` (LLClientView.cs:2119), `SendMapItemReply` (LLClientView.cs:2037), `SendObjectPropertiesReply` (LLClientView.cs:6202), `SendRegionHandshake` (LLClientView.cs:930), `SendSimStats` (LLClientView.cs:6125), `SendTaskInventory` (LLClientView.cs:2971) | — not a packet: the send-wrapper artifact of the extraction | — | — |
| SendXfer | `SendXferPacket` (LLClientView.cs:2998) | `AvatarPacket::Xfer` (download chunks) | does | — |
| SetFollowCamProperties | `SendSetFollowCamProperties` (LLClientView.cs:13103) | `entity_feed.rs` `AvatarPacket::SetFollowCamProperties` | does | — |
| SimulatorViewerTimeMessage | `SendViewerTime` (LLClientView.cs:3350) | `entity_feed.rs` `AvatarPacket::ViewerTime`; `viewer_time.rs` | does | P5.80e |
| SoundTrigger | `SendCantSitBecauseChildAgentResponse`, `SendTriggeredSound` (LLClientView.cs:3327) | `entity_feed.rs` `AvatarPacket::TriggeredSound` | does | — |
| TelehubInfo | `SendTelehubInfo` (LLClientView.cs:6727) | `entity_feed.rs` `AvatarPacket::TelehubInfo` | does | — |
| TeleportFailed | `SendTeleportFailed` (LLClientView.cs:2285) | `source_hop.rs:1579`, `teleport.rs` | does | — |
| TeleportFinish | `SendRegionTeleport` | `source_hop.rs` | does | — |
| TeleportLocal | `SendLocalTeleport` (LLClientView.cs:2242) | `source_hop.rs:1853`, `teleport.rs` | does | — |
| TeleportProgress | `SendTeleportProgress` (LLClientView.cs:2309) | — | nothing — dropped | no row |
| TeleportStart | `SendTeleportStart` (LLClientView.cs:2299) | `source_hop.rs:1846`, `teleport.rs` | does | — |
| TerminateFriendship | `SendTerminateFriend` (LLClientView.cs:4167) | — | nothing — dropped | no row |
| TransferInfo | `SendAsset` (LLClientView.cs:3726), `SendAssetNotFound` (LLClientView.cs:3810) | — | nothing — dropped; `SendAsset` writes this and then its two chunk loops' `TransferPacket` (3769, 3802), which the extraction gave no row of its own | Q939 |
| TransferAbort | `SendTransferAbort` (LLClientView.cs:3318) | — | nothing — dropped | Q939 |
| UUIDGroupNameReply | `SendGroupNameReply` (LLClientView.cs:3595) | — | nothing — dropped | no row |
| UUIDNameReply | `SendNameReply` (LLClientView.cs:8442) | `names.rs` | does | — |
| UpdateCreateInventoryItem | `SendInventoryItemCreateUpdate` (LLClientView.cs:2861) | `entity_feed.rs` `AvatarPacket::CreateUpdate` | does | — |
| UseCachedMuteList | `SendUseCachedMuteList` (LLClientView.cs:4483) | — | nothing — dropped | P6.35a |
| UserInfoReply | `SendUserInfoReply` (LLClientView.cs:4453) | — | nothing — dropped | no row |
| ViewerEffect | `SendViewerEffect` (LLClientView.cs:3367) | — | nothing — dropped | no row |

The table holds 112 names: 109 packet names, of which 51 have a Ferroan send site and 58 do not, and three artifacts of the extraction that name no packet and so carry no verdict. They stay in the table because they are what the extraction produced, and the three are: `Out` from `OutPacket`, `LLClientView`'s own send entry point (`LLClientView.cs:12895`); `Outgoing` from `OutgoingPacket`, the wrapper that carries a send's client, buffer, sequence number and throttle category (`OutgoingPacket.cs:42`); and `SendUDP` from `SendUDPPacket`, the UDP server's send method (`LLUDPServer.cs:896`). The `LayerData` row's "nothing — dropped" was wrong at the base — the wind packet has a send site there, and the row now names it — so the base split reads 51 and 58 rather than 50 and 59. Q738, merged after this survey's base, gave `ConfirmXfer` a send site, so the split reads 52 and 57 at the merged tip.

## Event-queue events the pin sends to a viewer

| Event | Pin | Ferroan | Row |
|---|---|---|---|
| `ObjectPhysicsProperties` | `EventQueueGetHandlers.cs:440` | event `object-physics` (`event_queue.rs` `enqueue`) | — |
| `ParcelProperties` | `LLClientView.cs:6773` | event `parcel-properties` | — |
| `BulkUpdateInventory` | `EventQueueGetHandlers.cs:470` | event `inventory-give` (Q625) and `AvatarPacket::BulkUpdate` (Q683) | Q625, Q683 |
| `WindLightRefresh` | `EventQueueGetHandlers.cs:455` | `event_queue.rs:95` | — |
| `TeleportFinish` | `EventQueueGetHandlers.cs:125` | `source_hop.rs` | — |
| `RemoveInventoryItem` | `LLClientView.cs:13570` | enqueued on removal | — |
| `EnableSimulator` | `EventQueueGetHandlers.cs:80` | `children.rs:1460` | — |
| `EstablishAgentCommunication` | `EventQueueGetHandlers.cs:98` | `children.rs:1473` | — |
| `CrossedRegion` | `EventQueueGetHandlers.cs:150` | nothing — dropped | no row (crossing itself is done: P2.2b2 etc.) |
| `ScriptRunningReply` | `EventQueueGetHandlers.cs:412` | nothing — dropped | no row (script control) |
| `LandStatReply` | `LLClientView.cs:3641` | nothing — dropped | P5.21 (Q742) |
| `RemoveInventoryFolder` | `LLClientView.cs:13599` | nothing — dropped | no row |
| `AvatarGroupsReply` | `LLClientView.cs:4184` | nothing — dropped | no row |
| `AgentGroupDataUpdate` | `LLClientView.cs:4184` | nothing — dropped | no row |
| `ChatterBox (five session events)` | `EventQueueGetHandlers.cs:232–277` | nothing — dropped | P6.12a, P6.12b |
| `SimConsoleResponse` | `RegionConsoleModule.cs:118` | nothing — dropped | no row |
