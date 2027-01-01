// Copyright (c) Contributors, http://opensimulator.org/
// See CONTRIBUTORS.TXT for a full list of copyright holders.
//
// Redistribution and use in source and binary forms, with or without
// modification, are permitted provided that the following conditions are met:
//     * Redistributions of source code must retain the above copyright
//       notice, this list of conditions and the following disclaimer.
//     * Redistributions in binary form must reproduce the above copyright
//       notice, this list of conditions and the following disclaimer in the
//       documentation and/or other materials provided with the distribution.
//     * Neither the name of the OpenSimulator Project nor the
//       names of its contributors may be used to endorse or promote products
//       derived from this software without specific prior written permission.
//
// THIS SOFTWARE IS PROVIDED BY THE DEVELOPERS ``AS IS'' AND ANY
// EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED
// WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
// DISCLAIMED. IN NO EVENT SHALL THE CONTRIBUTORS BE LIABLE FOR ANY
// DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES
// (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES;
// LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND
// ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
// (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
// SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
//
// Source/OpenSim.Region.ClientStack.LindenCaps/ExperienceModule.cs at
// 7dbaf74dd6d4c520d31875b7e37a31fade29323a has no licence header.
// LICENSE.txt at that revision says OpenSimulator-originated code is BSD
// (Copyright (c) Contributors, http://opensimulator.org/, the notice above)
// and new Tranquillity files are MPL-2.0:
//
// Copyright (c) 2025 Utopia Skye LLC
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// The file's history in Tranquillity starts in 2023, so which of the two
// applies is not certain. This port keeps both. Both allow the port to
// form part of Ferroan's MIT-licensed work.
//
// Ported to Rust for Ferroan from
//   Source/OpenSim.Region.ClientStack.LindenCaps/ExperienceModule.cs
//     (`Initialise` 45–64, the `[Experience] Enabled` gate at 47–61,
//      `AddRegion`/`RemoveRegion`/`RegionLoaded` 68–111, `OnNewClient`
//      113–116, `RegisterCaps` 131–165, `HandleExperiencePreferences`
//      169–188 and `HandleGetExperiencePreferences` 213–238 for Q644,
//      `HandleDeleteExperiencePreferences` 190–211,
//      `HandlePutExperiencePreferences` 240–271, `HandleAgentExperiences`
//      278–337, `CanAcquireExperience` 342–351 and `ForgetExperiencePermissions`
//      389–404 for Q669,
//      `GetExperiencePermission` 355–365 and `SetExperiencePermissions`
//      367–387 for Q644, `GetAllowedExperiences` 406–421,
//      `GetBlockedExperiences` 423–438, `GetAgentExperiences` 440–443,
//      `GetExperienceInfo` 445–459, `FindExperiencesByName` 504–507,
//      `GetGroupExperiences` 509–512, `GetAdminExperiences` 524–550,
//      `GetConributorExperiences` 552–578, `IsExperienceAdmin` 580–604,
//      `IsExperienceContributor` 606–630, the three `GetEstate*Experiences`
//      632–645, `FindExperienceByNameGetHandler` 771–861,
//      `ExperienceQueryGetHandler` 871–907, `GroupExperiencesGetHandler`
//      909–948, `IsExperienceContributorGetHandler` 1135–1171,
//      `IsExperienceAdminGetHandler` 1173–1207,
//      `RegionExperiencesGetHandler` 1209–1284,
//      `GetExperienceInfoGetHandler` 1286–1349,
//      `GetCreatorExperiencesGetHandler` 1351–1396,
//      `GetAdminExperiencesGetHandler` 1398–1443,
//      `GetExperiencesGetHandler` 1448–1510, `GetMetadataPostHandler`
//      950–1019 and `UpdateExperiencePostHandler` 1021–1133)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// This file carries all fourteen names `RegisterCaps` registers. The write half
// — `AgentExperiences` GET and POST, `UpdateExperience`, `GetMetadata`,
// `ExperiencePreferences` PUT and DELETE — is P5.51c (Q669): the region's
// startup binds both handles the write half needs, `stage_estate` the
// `AcquireContext` behind `CanAcquireExperience` and `stage_workers` the
// `FrameMetadataScene` over the frame-thread inventory read `GetMetadata`
// needs, and both still fail closed to an answer the pin itself gives when
// the thing it reads is absent. The wiring, the witnesses and the record of
// the stretch that stood unbound are in
// [docs/found/Q669.md](../../../docs/found/Q669.md). Two further files are
// behind behaviour the write handlers follow without porting:
// `Scene.CanIssueEstateCommand` and `Scene.IsAdministrator`
// (`Source/OpenSim.Region.Framework/Scenes/Scene.Permissions.cs` 867–879,
// 911–923), which answer true with no handler subscribed, and
// `SceneGraph.GetSceneObjectPart`
// (`Source/OpenSim.Region.Framework/Scenes/SceneGraph.cs` 1316–1334), the
// part lookup `GetMetadataPostHandler`'s two reads go through.
// `ExperiencePreferences` GET with the permission cache is
// P5.52 (Q644), which this file carries: the cache itself rides
// [`ExperienceClient`](crate::experience::ExperienceClient), whose
// `fill_permissions`, `permission`, `allowed_experiences`,
// `blocked_experiences` and `set_permissions` port `OnNewClient` 113–116,
// `GetExperiencePermission` 355–365, the two list reads 406–438 and
// `SetExperiencePermissions`' service-and-cache half 367–387 — the `!allow`
// script branch at 377–384 is P5.52a (Q721). The key-value calls are
// P5.53 (Q642). The estate lists `RegionExperiences` reads are stored by
// P5.16d (Q720) and read back by P5.54 (Q722); until then this answers the
// empty estate.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The experience capabilities: the ten GET handlers
//! `ExperienceModule.RegisterCaps` 131–165 registers when the module is on,
//! each answered from the region's experience connector
//! ([`ExperienceClient`](crate::experience::ExperienceClient), Q641) and the
//! groups client, shaped to the LLSD the pinned handlers write — the
//! `ExperiencePreferences` cap's GET (`HandleGetExperiencePreferences`
//! 213–238), answered from the connect-time permission cache the module methods
//! read (Q644), and the whole write half (Q669): `AgentExperiences` GET and
//! POST (`HandleAgentExperiences` 278–337), `ExperiencePreferences` PUT and
//! DELETE (240–271, 190–211) and the two POST handlers `UpdateExperience`
//! (1021–1133) and `GetMetadata` (950–1019) carry.
//!
//! Two handles the write half needs are bound through [`OnceLock`]:
//! [`ExperienceCaps::bind_acquire`], which supplies `CanAcquireExperience`
//! 342–351's gate, and the region binds it after its estate store loads, the
//! way the region-info cap's gate is bound; and
//! [`ExperienceCaps::bind_metadata_scene`], which supplies
//! `GetMetadataPostHandler`'s two scene reads, and the region binds
//! [`FrameMetadataScene`] at its startup, where the media capability binds its
//! scene. Both fail closed to an answer the pin itself gives when the thing it
//! reads is absent, so a region that somehow started without either handle
//! answers the pin's refusal documents and says so at debug;
//! [docs/found/Q669.md](../../../docs/found/Q669.md) records the wiring.
//!
//! The gate is `ExperienceModule.Initialise` 47–61: the `[Experience]`
//! section must exist and its `Enabled` key read as the string `true`
//! (`GetString("Enabled", "false") == "true"`, 51 — a case-sensitive compare,
//! so `True` and `1` leave the module off, as
//! [the plan](../../../docs/plans/PHASE5-REGION-FEATURES.md) section 2 records).
//! With it off no cap is granted; with it on all fourteen names
//! `RegisterCaps` registers are [`grant`](self::grant)ed and answered here.
//!
//! The pin registers these caps from `RegionLoaded` 93–111, which returns
//! before subscribing `OnRegisterCaps` when no `IExperienceService` is
//! registered, so at the pin a region with `[Experience] Enabled = true` but
//! no connector registers nothing. Ferroan grants on `Enabled` alone — the
//! row's gate — and a handler whose connector is off answers
//! [`CapAnswer::miss`], the 404 a request to an unregistered cap path takes;
//! [docs/found/Q643.md](../../../docs/found/Q643.md) records the seed's extra
//! names in that misconfiguration.
//!
//! The agent's permission cache is this module's (P5.52, Q644): the pin fills
//! it at connect (`OnNewClient` 113–116) and reads it from `GetExperiences`
//! and `ExperiencePreferences` GET. Ferroan carries it on
//! [`ExperienceClient`](crate::experience::ExperienceClient) — the handle the
//! caps chain and the login path share — filled by the region's login path
//! where the pin's `TriggerOnNewClient` runs, and read here through
//! [`ExperienceCaps::allowed_experiences`] and
//! [`ExperienceCaps::blocked_experiences`]; Q643's staleness difference
//! (deviation 2 in [docs/found/Q643.md](../../../docs/found/Q643.md)) is
//! closed. The estate's experience lists are not available to this crate yet
//! (`RegionInfo.EstateSettings`; P5.16d, Q720, stores them and P5.54, Q722,
//! reads them, so `RegionExperiences` answers the empty estate). The group
//! powers `GetAdminExperiences`, `GetCreatorExperiences` and the two
//! `IsExperience*` reads take from `presence.ControllingClient`
//! come from [`GroupsClient::memberships`], the same groups-service rows the
//! pin's module caches at connect.
//!
//! Every reply is the pinned handler's bytes, built by the same `string.Format`
//! pieces the pin's handler uses, and the byte-exact comparison is
//! [tools/experience-caps-oracle](../../../tools/experience-caps-oracle/README.md):
//! `cargo xtask experience caps-generate` writes
//! [`fixtures/experience/caps.json`](../../../fixtures/experience/README.md) —
//! 9 gate rows and 55 handler rows, and both halves of each the pin's own — and
//! `cargo xtask experience caps-verify` requires the same document, so a pin
//! move moves the fixture instead of passing quietly.
//! `every_recorded_cap_answers_the_pinned_bytes`, at the foot of this file,
//! replays all 55 handler rows through the real path and compares the status,
//! the content type, the whole body and its digest with the forms the client
//! posted. Four rows sit on that test's `NOT_REPRODUCED` table and each names
//! the deviation it stands for in `docs/found/Q643.md` — the fifth, `permissions
//! agent never seen`, came off the table with Q644's cache, which answers it the
//! pin's own bytes; the deterministic core — the gate, the grant, the query
//! parsing, the union, the escaping, the map's format and the bounds — has its
//! own tests beside it. A rule the pin's own
//! runtime carries is not transcribed here where the repository already has one:
//! `FindExperienceByName`'s `int.TryParse` is `ferroan_services::parse_i32`'s
//! strip — U+0009–U+000D and U+0020, and a trailing NUL — and not `str::trim()`,
//! which takes the whole Unicode whitespace set and refuses that NUL.
//!
//! Q644's capture is the second document of the same oracle:
//! `cargo xtask experience preferences-generate|preferences-verify` writes and
//! requires [`fixtures/experience/preferences.json`](../../../fixtures/experience/README.md)
//! — the permission cache's fill, the three answers `GetExperiencePermission`
//! gives, `SetExperiencePermissions`' writes and the `ExperiencePreferences`
//! GET's bytes, both halves the pin's — replayed by
//! `every_recorded_preference_step_answers_the_pinned_values`.
//!
//! Q669's capture is the third document of the same oracle:
//! `cargo xtask experience write-generate|write-verify` writes and requires
//! [`fixtures/experience/write.json`](../../../fixtures/experience/README.md)
//! — the rows and their steps over the four write names, both halves the pin's,
//! the two POST caps served over a loopback `BaseHttpServer` so the 500 of a
//! throw is the layer's own — replayed by
//! `every_recorded_write_row_answers_the_pinned_values`, which compares the
//! status, the content type, the whole body, its digest and the set of forms
//! the client posted against the forms the pin's own connector posted, and
//! `the_recorded_coercion_rows_answer_what_rust_mirrors_answer`, which reads the
//! 116 coercion rows back and compares each against Rust's own mirror of the
//! accessor it measured. The
//! three request bodies the write half reads are charged before their parse:
//! [`region.experience-preferences-body`](../../../docs/limits/region.experience-preferences-body.md),
//! [`region.experience-update-body`](../../../docs/limits/region.experience-update-body.md)
//! and [`region.experience-metadata-body`](../../../docs/limits/region.experience-metadata-body.md).

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};

use axum::http::StatusCode;
use ferroan_client::{CapAnswer, CapExchange, CapGrantSet, CapService, CapTarget};
use ferroan_config::Config;
use ferroan_diag::{
    self, EXPERIENCE_LLSD, EXPERIENCE_METADATA_BODY, EXPERIENCE_PREFERENCES_BODY,
    EXPERIENCE_UPDATE_BODY, HTTP_FIELDS, HTTP_QUERY_BYTES, Kind,
};
use ferroan_llsd::{Llsd, from_xml};
use ferroan_scene::{Reservation, RevokeWalk, TerrainError, TerrainFrame};
use ferroan_services::experience::{ExperienceInfo, ExperiencePermission};
use ferroan_services::parse_i32;
use uuid::Uuid;

use crate::experience::{ExperienceClient, ExperienceClientError, omv_parse_id, omv_try_parse_id};
use crate::groups::GroupsClient;
use crate::lsl_http::html_encode;
use crate::region_info_write::{osd_i32, parse_body};
use crate::staff::StaffGate;

/// `[Experience]`, the section `ExperienceModule.Initialise` reads (47).
const SECTION: &str = "Experience";
/// The key `Initialise` reads inside it (51).
const ENABLED_KEY: &str = "Enabled";
/// The key `Initialise` reads inside it for the acquire policy (61):
/// `config.GetString("ExperienceCreators", "EstateManagersAndRegionOwners")`.
/// Nini strips a value's surrounding quotes, so this is the same read the
/// pin's is and the same value a quoted spelling carries.
const ACQUIRE_KEY: &str = "ExperienceCreators";
/// The default that read gives when the section or the key is absent, and the
/// `default:` arm `CanAcquireExperience` 348–349 takes for every value the
/// switch names none of.
const DEFAULT_ACQUIRE_POLICY: &str = "EstateManagersAndRegionOwners";
/// `ExperienceFlags.Grid` (`IExperienceService.cs` 18): the property a
/// `HandleAgentExperiences` create carries (296), grid-wide and enabled.
const EXPERIENCE_FLAG_GRID: i32 = 1 << 4;
/// `ExperienceFlags.Disabled` (`IExperienceService.cs` 20): the one bit
/// `UpdateExperiencePostHandler` 1096–1103 writes itself, set from the body's
/// `properties` and cleared when the body does not carry it, while every other
/// bit keeps what the stored info held.
const EXPERIENCE_FLAG_DISABLED: i32 = 1 << 6;

/// The ten read capability names `RegisterCaps` 131–165 registers, in the
/// order it registers them. The write names — `AgentExperiences` (GET and POST
/// on one URL, 141–145), `UpdateExperience` (150), `GetMetadata` (151) and
/// `ExperiencePreferences` (161–165) — belong to Q669 and Q644.
pub const GET_EXPERIENCES: &str = "GetExperiences";
pub const GET_ADMIN_EXPERIENCES: &str = "GetAdminExperiences";
pub const GET_CREATOR_EXPERIENCES: &str = "GetCreatorExperiences";
pub const GET_EXPERIENCE_INFO: &str = "GetExperienceInfo";
pub const IS_EXPERIENCE_ADMIN: &str = "IsExperienceAdmin";
pub const IS_EXPERIENCE_CONTRIBUTOR: &str = "IsExperienceContributor";
pub const REGION_EXPERIENCES: &str = "RegionExperiences";
pub const GROUP_EXPERIENCES: &str = "GroupExperiences";
pub const FIND_EXPERIENCE_BY_NAME: &str = "FindExperienceByName";
pub const EXPERIENCE_QUERY: &str = "ExperienceQuery";
/// `ExperiencePreferences`, registered last by `RegisterCaps` 161–165 through
/// `RegisterSimpleHandler`: one URL for GET, PUT and DELETE, dispatched inside
/// the handler (169–188). Q644 ports the GET and the permission cache behind
/// it; Q669 ports the PUT (`HandlePutExperiencePreferences` 240–271, storing
/// allow through `SetExperiencePermissions` 367–387) and the DELETE
/// (`HandleDeleteExperiencePreferences` 190–211, forgetting through
/// `ForgetExperiencePermissions` 389–404).
pub const EXPERIENCE_PREFERENCES: &str = "ExperiencePreferences";
/// `AgentExperiences`, registered by `RegisterCaps` 141–145 through
/// `RegisterSimpleHandler` at a `UUID.Random()` path: one URL for the viewer's
/// Owned tab (GET) and its Acquire button (POST), both answered by
/// `HandleAgentExperiences` 278–337, which creates on the POST alone when
/// `CanAcquireExperience` 342–351 allows it.
pub const AGENT_EXPERIENCES: &str = "AgentExperiences";
/// `UpdateExperience`, registered by `RegisterCaps` 150 as a POST handler
/// (`UpdateExperiencePostHandler` 1021–1133).
pub const UPDATE_EXPERIENCE: &str = "UpdateExperience";
/// `GetMetadata`, registered by `RegisterCaps` 151 as a POST handler
/// (`GetMetadataPostHandler` 950–1019).
pub const GET_METADATA: &str = "GetMetadata";

/// All fourteen names in the order `RegisterCaps` 131–165 registers them, which
/// is the order the capture's gate rows read them back off the `Caps` the
/// scene's own event produced: the ten read ones (Q643) with the four write ones
/// between them — `AgentExperiences` (141–145), `UpdateExperience` (150),
/// `GetMetadata` (151) and `ExperiencePreferences` (161–165), the last of them
/// since Q644 and the other three since Q669. Q643's grant was the ten read
/// names and then `ExperiencePreferences`, the only write name it had, and both
/// lists keep their relative order inside this one.
///
/// The two `RegisterSimpleHandler` names dispatch the method inside the handler
/// and the two POST handlers take no other method, which is
/// [`handle`](Self::handle)'s business and not the grant's.
const REGISTERED_CAPS: &[&str] = &[
    GET_EXPERIENCES,
    GET_ADMIN_EXPERIENCES,
    GET_CREATOR_EXPERIENCES,
    AGENT_EXPERIENCES,
    GET_EXPERIENCE_INFO,
    IS_EXPERIENCE_ADMIN,
    IS_EXPERIENCE_CONTRIBUTOR,
    REGION_EXPERIENCES,
    UPDATE_EXPERIENCE,
    GET_METADATA,
    GROUP_EXPERIENCES,
    FIND_EXPERIENCE_BY_NAME,
    EXPERIENCE_QUERY,
    EXPERIENCE_PREFERENCES,
];

/// `OpenMetaverse.GroupPowers.ExperienceAdmin`, bit 49: the power a group must
/// carry for its experiences to join `GetAdminExperiences` and for
/// `IsExperienceAdmin` to answer true. Measured out of the pin's
/// `UtopiaSkye.OpenMetaverse` 1.2.9 assembly (`.scratch/enumprobe`, the same
/// dump [docs/found/Q33d.md](../../../docs/found/Q33d.md) records): 52 names,
/// `None` at 0 and 51 powers of two running 1 through 51, this one at
/// 562949953421312.
const EXPERIENCE_ADMIN: u64 = 1 << 49;
/// `OpenMetaverse.GroupPowers.ExperienceCreator`, bit 50 (1125899906842624),
/// the same dump's name for `GetCreatorExperiences` and
/// `IsExperienceContributor`.
const EXPERIENCE_CREATOR: u64 = 1 << 50;

/// One reply. The pin's handlers cap nothing they write — `FindExperienceByName`
/// pages over every match the service returns and `GetExperienceInfo` writes one
/// map per requested id — so the body is bounded here as the inventory fetch
/// (`inventory.fetch-llsd`) and the media get (`region.object-media-llsd`) bound
/// theirs, and refused past it under this id. The service reply the body is
/// built from is already inside the connector's 1 MiB
/// (`http.response-bytes`); the markup each experience adds is what this covers.
/// The three loops whose body grows with what a request or the service names
/// charge this bound as the body grows ([`charge_body`]), so none builds a body
/// past it before [`llsd_reply`] looks at its length; the final check stays as
/// the backstop for everything the loops do not grow.
const MAX_LLSD: usize = 2 * 1024 * 1024;
/// The raw query string, as `ferroan_http` bounds a service query. The pin's
/// `HttpUtility.ParseQueryString` caps nothing, so a longer query is refused
/// here and reported under `http.query-bytes`.
const MAX_QUERY_BYTES: usize = 1024 * 1024;
/// The query terms, as `ferroan_http` caps a service form's fields.
const MAX_QUERY_FIELDS: usize = 4096;
/// The `ExperiencePreferences` PUT body. The pin reads the request stream whole
/// (`HandlePutExperiencePreferences` 242, through `OSDParser.DeserializeLLSDXml`)
/// and caps nothing; the body it carries is one map whose one key is an
/// experience id and whose value is `{permission: <string>}`, so the bound is
/// the count `region.object-media-whitelist-bytes` keeps — far past the largest
/// legitimate body, and charged before the parse builds a tree from it.
/// `docs/limits/region.experience-preferences-body.md` records it.
const MAX_PREFERENCES_BODY: usize = 64 * 1024;
/// The `UpdateExperience` POST body: the profile's eight fields and the
/// HTML-encoded `extended_metadata` document inside them. `ReadFully`
/// (1520–1537) reads the stream to its end with no cap, so the bound is the
/// region's general inbound POST count, `http.post-body`'s 1 MiB, charged
/// before the parse. `docs/limits/region.experience-update-body.md` records it.
const MAX_UPDATE_BODY: usize = 1024 * 1024;
/// The `GetMetadata` POST body: `object-id` and `item-id`, two ids and nothing
/// else. The same `ReadFully` reads it, and the bound is the count
/// `region.object-media-url-bytes` keeps. `docs/limits/region.experience-metadata-body.md`
/// records it.
const MAX_METADATA_BODY: usize = 16 * 1024;
/// The content type the pin's HTTP layer writes when a handler sets none. The
/// read handlers return their bytes from `ProcessRequest` and touch neither
/// `StatusCode` nor `ContentType`, so the reply carries the layer's default —
/// `OSHttpServer/HttpResponse.cs` `DefaultContentType`, the value
/// `crates/ferroan-region/src/object_media.rs` reads from the same assembly.
const CONTENT_TYPE: &str = "text/html;charset=UTF-8";

/// `ExperienceModule.Initialise` 47–61: on when the `[Experience]` section
/// exists and its `Enabled` key is the string `true`. Nini strips a value's
/// surrounding quotes, so `"true"` reads on, but the compare is exact: a value
/// carrying whitespace inside its quotes, and `True`, `TRUE` and `1`, all read
/// off, as `config.GetString("Enabled", "false") == "true"` answers them off at
/// the pin. A section without the key, and no section at all, read off.
pub fn enabled(config: &Config) -> bool {
    config.get(SECTION, ENABLED_KEY) == Some("true")
}

/// Grant the fourteen names `RegisterCaps` 131–165 registers when the module is
/// on, in the order it registers them ([`REGISTERED_CAPS`]). Each becomes a
/// random path per agent, as `RegisterHandler` and `RegisterSimpleHandler` both
/// build `"/caps/{UUID.Random()}"`. `Initialise` reads `Enabled` with
/// `GetString` and a string compare, which throws nothing, so this returns no
/// error the way the media grant's Nini `GetBoolean` throw does.
pub fn grant(grants: &mut CapGrantSet, config: &Config) {
    if !enabled(config) {
        return;
    }
    for name in REGISTERED_CAPS {
        grants.grant(*name, CapTarget::Local);
    }
}

/// `CanAcquireExperience` 342–351's two inputs: the policy `Initialise` 61
/// reads and the region's staff gate, the pin's `m_scene.Permissions`.
///
/// The gate is the region's `StaffGate`, the port of `ScenePermissions` behind
/// it, and it is bound after the estate store loads — the same handle
/// `RegionInfoWriteCaps` holds — because the estate owner and the manager list
/// it answers from are what the store holds.
#[derive(Clone)]
pub struct AcquireContext {
    policy: String,
    gate: StaffGate,
}

impl AcquireContext {
    /// `Initialise` 61's read over the region's config, with the gate the
    /// region's estate load produced.
    pub fn new(config: &Config, gate: StaffGate) -> Self {
        Self {
            policy: config
                .get(SECTION, ACQUIRE_KEY)
                .unwrap_or(DEFAULT_ACQUIRE_POLICY)
                .to_owned(),
            gate,
        }
    }

    /// `CanAcquireExperience` 342–351. The switch is C#'s, which compares the
    /// policy string ordinally and case-sensitively: `Anyone` always answers
    /// (346), `AdminsOnly` asks `m_scene.Permissions.IsAdministrator` (347,
    /// `Scene.Permissions.cs` 911–923, which answers true with no handler
    /// subscribed) and every other value — the default
    /// `EstateManagersAndRegionOwners` included — asks
    /// `CanIssueEstateCommand(agent, false)` (348–349,
    /// `Scene.Permissions.cs` 867–879).
    fn permits(&self, agent: Uuid) -> bool {
        match self.policy.as_str() {
            "Anyone" => true,
            "AdminsOnly" => self.gate.is_administrator(agent),
            _ => self.gate.can_issue_estate_command(agent),
        }
    }
}

/// What `GetMetadataPostHandler` 996–1002's two lookups answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MetadataItem {
    /// The part is absent (998) or the part holds no such item (1002): the
    /// handler answers `<llsd><undef/></llsd>` (1017).
    Missing,
    /// The task-inventory item, carrying its `ExperienceID` (1007). The handler
    /// writes the `experience` key only when that id is not the zero UUID, and
    /// an empty map is the answer when it is.
    Experience(Uuid),
}

/// The scene read `GetMetadataPostHandler` 996–1002 makes:
/// `m_Scene.GetSceneObjectPart(object_id)` and then
/// `scene_object.Inventory.GetInventoryItem(item_id)`.
///
/// Ferroan's scene reads run on the frame thread, so a runtime prim and every
/// edit the frame has applied are visible (D6, as `object_media`'s read is),
/// and the answer arrives as a future for that reason. [`FrameMetadataScene`]
/// is the binding a running region supplies — the frame-thread read behind
/// this trait, wired at the region's startup — and the seam fails closed to
/// the pin's own absent-part document until it is.
pub trait MetadataScene: Send + Sync + 'static {
    /// The item's `ExperienceID`, or [`MetadataItem::Missing`] for a part or an
    /// item the scene does not hold.
    fn item_experience(
        &self,
        object: Uuid,
        item: Uuid,
    ) -> Pin<Box<dyn Future<Output = MetadataItem> + Send + '_>>;
}

/// The [`MetadataScene`] a running region binds: the frame-thread read
/// [`TerrainFrame::item_experience`] behind the trait, so `GetMetadata`
/// answers what the scene holds now (D6), as
/// [`ObjectMedia::bind_scene`](crate::object_media::ObjectMedia::bind_scene)
/// binds the media capability's scene. The region's startup binds it where the
/// media capability binds its own.
///
/// A read the frame cannot answer — a stopped frame, a queue that closed with
/// it — says so at debug and answers [`MetadataItem::Missing`], the same answer
/// the unbound seam gives and the pin gives for a part or an item the scene
/// does not hold: the absent-part document, never an id this side invented.
pub struct FrameMetadataScene {
    frame: Arc<TerrainFrame>,
}

impl FrameMetadataScene {
    /// The scene read over one region's frame.
    pub fn new(frame: Arc<TerrainFrame>) -> Self {
        Self { frame }
    }
}

impl MetadataScene for FrameMetadataScene {
    fn item_experience(
        &self,
        object: Uuid,
        item: Uuid,
    ) -> Pin<Box<dyn Future<Output = MetadataItem> + Send + '_>> {
        let frame = Arc::clone(&self.frame);
        Box::pin(async move {
            match frame.item_experience(object, item) {
                Ok(pending) => match pending.wait().await {
                    Ok(Some(experience)) => MetadataItem::Experience(experience),
                    Ok(None) => MetadataItem::Missing,
                    Err(error) => {
                        tracing::debug!(
                            "ferroan-region: the GetMetadata scene read was not applied: {error}"
                        );
                        MetadataItem::Missing
                    }
                },
                Err(error) => {
                    tracing::debug!(
                        "ferroan-region: the GetMetadata scene read was not sent: {error}"
                    );
                    MetadataItem::Missing
                }
            }
        })
    }
}

/// The block cause's hop to the frame (Q721): the
/// `UpdateScriptExperiencePerms` call `SetExperiencePermissions` makes at 382
/// when the avatar blocked an Experience from the experience profile
/// (`ExperienceModule.cs` 656–699 at Pin10
/// `7dbaf74dd6d4c520d31875b7e37a31fade29323a`).
///
/// The answer arrives as a future and not as a post (Q721's review FIX 3), which
/// is the one thing this row's first cut got wrong. 382 is a plain synchronous
/// call inside `SetExperiencePermissions`, that method returns at 386, and its
/// caller builds and sends the HTTP reply after it returns
/// (`BaseHttpServer.cs` 711-717 at Pin10) — so the pin's block confirmation
/// follows the walk, the grant clear at 707-708 and the denial post at 712-715,
/// and a viewer that blocks and then allows in the same breath cannot have its
/// allow read by a walk that has not run yet. The future carries
/// [`RevokeWalk`], the walk's own outcome, and `Err` is a stopped frame or a
/// queue that closed with it.
///
/// The frame still never waits for the experience service, and the post still
/// rides the frame's own request channel behind every request posted before it,
/// which is the order two causes keep when they come together; what waits is the
/// CAPS handler, on the tokio side, exactly as the pin's HTTP handler waits on
/// the frame thread's synchronous call. The shape is [`MetadataScene::item_experience`]'s
/// and for the same reason.
pub trait RevokeScene: Send + Sync + 'static {
    /// Post `agent`'s block of `experience` to the frame's revocation walk and
    /// answer what the walk made of it.
    ///
    /// `reservation` is the place the caller spent against
    /// [`MAX_EXPERIENCE_REVOKE_INFLIGHT`] **before** it stored the block (Q721's
    /// review FIX A and FIX B), and it belongs to the queued work and not to this
    /// call's future: the transport can drop the future holding this one while the
    /// work waits, and a place given back by that drop is given back before the
    /// scan has run. [`FrameRevokeScene`] moves it into the frame's own request; an
    /// implementer that answers the walk itself gives it back when the answer is
    /// made, and one that holds the walk holds it until the walk is let out.
    fn experience_revoke(
        &self,
        agent: Uuid,
        experience: Uuid,
        reservation: Reservation,
    ) -> Pin<Box<dyn Future<Output = Result<RevokeWalk, TerrainError>> + Send + '_>>;
}

/// The [`RevokeScene`] a running region binds: the frame's own door behind the
/// trait, wired at the region's startup where [`FrameMetadataScene`] is wired.
/// An unbound caps chain posts nothing and says so at debug, which is the shape
/// this row started from and the shape a test that drives the PUT without a frame
/// runs.
pub struct FrameRevokeScene {
    frame: Arc<TerrainFrame>,
}

impl FrameRevokeScene {
    /// The block cause over one region's frame.
    pub fn new(frame: Arc<TerrainFrame>) -> Self {
        Self { frame }
    }
}

impl RevokeScene for FrameRevokeScene {
    fn experience_revoke(
        &self,
        agent: Uuid,
        experience: Uuid,
        reservation: Reservation,
    ) -> Pin<Box<dyn Future<Output = Result<RevokeWalk, TerrainError>> + Send + '_>> {
        let frame = Arc::clone(&self.frame);
        Box::pin(async move {
            // The reservation rides the frame's request and not this future
            // (Q721's review FIX B): a transport that drops this future while the
            // request waits must not give the caller's place back before the scan
            // has run. A frame that refuses the post drops it on the way out, which
            // is the give-back on that path.
            let pending = frame.experience_revoke(agent, experience, Some(reservation))?;
            pending.wait().await
        })
    }
}

/// The read capabilities for one region. The connector and the groups client
/// are the two sources the read handlers read; both are the config's, cloned
/// in. The three handles the write handlers need and the read handlers do not —
/// the acquire gate, the scene read and the block cause's hop to the frame (Q721)
/// — are bound after the region's startup, as
/// [`ObjectMedia::bind_scene`](crate::object_media::ObjectMedia::bind_scene)
/// binds the media capability's.
#[derive(Clone)]
pub struct ExperienceCaps {
    experience: ExperienceClient,
    groups: GroupsClient,
    acquire: OnceLock<AcquireContext>,
    metadata: OnceLock<Arc<dyn MetadataScene>>,
    /// The block cause's hop to the frame (Q721), bound after the region's
    /// startup beside the other two handles.
    revoke: OnceLock<Arc<dyn RevokeScene>>,
    /// The block walks this chain has posted and the frame has not answered yet
    /// (Q721's review FIX 4), spent **before the block is stored** and given back
    /// when the frame consumes the request that carries it (FIX A and FIX B),
    /// which is [`Reservation`]'s work and not this chain's own `fetch_sub`. An
    /// `Arc` and not a plain
    /// counter because [`ExperienceCaps`] is `Clone` and the region serves the
    /// same chain from every CAPS task; the figure is
    /// [`MAX_EXPERIENCE_REVOKE_INFLIGHT`].
    revoke_inflight: Arc<AtomicUsize>,
}

/// The block walks one region's chain may have outstanding at once
/// (Q721's review FIX 4), reported under
/// [`region.experience-revoke-inflight`](../../../docs/limits/region.experience-revoke-inflight.md).
///
/// 16 is the figure [`MAX_ESTATE_EXPERIENCE_INFLIGHT`](crate::estate_experience_door::MAX_ESTATE_EXPERIENCE_INFLIGHT) gives for requests the
/// frame has not answered, and one unit here is heavier: a block walk is a
/// whole-region scan of every live root and every item under it
/// (`ExperienceModule.cs` 668's `ForEachSOG` at Pin10), not one viewer packet.
/// Sixteen outstanding therefore reads as a frame thread that is not draining
/// rather than as a busy region, which is what the readout is for.
pub const MAX_EXPERIENCE_REVOKE_INFLIGHT: usize = 16;

impl ExperienceCaps {
    pub fn new(experience: ExperienceClient, groups: GroupsClient) -> Self {
        Self {
            experience,
            groups,
            acquire: OnceLock::new(),
            metadata: OnceLock::new(),
            revoke: OnceLock::new(),
            revoke_inflight: Arc::new(AtomicUsize::new(0)),
        }
    }

    /// Bind `CanAcquireExperience` 342–351's two inputs. The first binding
    /// wins, as every `OnceLock` binding here does; the region binds it once,
    /// after its estate store loads, and serves after that.
    pub fn bind_acquire(&self, context: AcquireContext) {
        let _ = self.acquire.set(context);
    }

    /// Bind the scene read `GetMetadataPostHandler` 996–1002 makes. The region
    /// binds [`FrameMetadataScene`] at its startup, where the media capability
    /// binds its own scene.
    pub fn bind_metadata_scene(&self, scene: Arc<dyn MetadataScene>) {
        let _ = self.metadata.set(scene);
    }

    /// The permission cache behind this chain (Q721), as the frame's revocation
    /// walk reads it through [`ferroan_scene::ExperienceAllowed`].
    ///
    /// A clone and not a second cache: `ExperienceClient` holds its
    /// `PermissionCache` behind an `Arc` (experience.rs 213) and its own doc at
    /// 208–209 records that a clone is a view of the same cache, so the region
    /// can hand one to the frame and keep serving the other. The region installs
    /// it on the frame at its startup, beside the two handles bound here.
    pub fn permission_cache(&self) -> ExperienceClient {
        self.experience.clone()
    }

    /// Bind the block cause's hop to the frame (Q721): the
    /// `UpdateScriptExperiencePerms` call `SetExperiencePermissions` makes at
    /// 382 when the avatar blocked an Experience. The region binds
    /// [`FrameRevokeScene`] at its startup beside the scene read; an unbound
    /// chain posts nothing and [`ExperienceCaps::post_block_revoke`] says so.
    pub fn bind_revoke_scene(&self, scene: Arc<dyn RevokeScene>) {
        let _ = self.revoke.set(scene);
    }

    /// Q721's `!allow` branch: `ExperienceModule.cs` 377–384 at Pin10
    /// `7dbaf74dd6d4c520d31875b7e37a31fade29323a`, reached only after
    /// [`Self::set_experience_permissions`] answered `updated` true, which is the
    /// pin's `if(updated)` at 370 and its cache write at 372–375 — the walk reads
    /// the cache at 664, so the `false` row has to be in it before the post goes
    /// and [`ExperienceClient::set_permissions`] puts it there before it answers.
    ///
    /// The frame's answer is **waited for** (Q721's review FIX 3), because the
    /// pin's 382 is synchronous inside `SetExperiencePermissions` and its caller
    /// sends the HTTP reply after that method returns at 386
    /// (`BaseHttpServer.cs` 711-717 at Pin10). Nothing is owed the viewer for the
    /// walk itself — the answer is the state document at 259-263 either way — but
    /// the grant clear at 707-708 and the denial post at 712-715 have happened
    /// before the PUT replies, so an `Allow` that lands after this block cannot
    /// be read by a walk that has not run yet and leave the grant standing.
    ///
    /// Spend one place under [`MAX_EXPERIENCE_REVOKE_INFLIGHT`], or report the
    /// refusal and answer `None` (Q721's review FIX A).
    ///
    /// The place is spent **before the block is stored** and not before the post,
    /// because the pin's 382 runs inside `SetExperiencePermissions` and its caller
    /// answers after that method returns at 386: every block the pin confirms has
    /// had its walk. A bound taken after the service write breaks that — the
    /// seventeenth PUT stores the block at 372–375, meets the refusal, and answers
    /// the empty 200 at 386 with its grant still active, and nothing re-derives it
    /// unless the avatar blocks again or enters a parcel that refuses the
    /// Experience. Reserving first means a refusal stores nothing: the viewer's
    /// block failed, the region is what it was, and the retry meets a frame that
    /// has drained.
    ///
    /// The place is given back when the frame **consumes** the request carrying it
    /// and not by this chain's returns, which is [`Reservation`]'s work (FIX B):
    /// the transport can drop the future holding the post while the request waits
    /// in the frame's unbounded channel, and a place released by that drop is
    /// released before the scan has run — sixteen cancellations would then queue
    /// sixteen whole-region scans with the counter reading zero.
    ///
    /// A disallowing body the service then refuses (`updated` false, the pin's
    /// `if(updated)` at 370) holds its place for the length of the write and gives
    /// it back when the handler answers. That is a place spent on a walk that never
    /// ran, and it is the price of reserving before the write rather than after the
    /// answer; the alternative is a block confirmed without the walk the pin runs.
    fn reserve_revoke(&self, agent: Uuid, experience: Uuid) -> Option<Reservation> {
        let waiting = self.revoke_inflight.fetch_add(1, Ordering::AcqRel);
        if waiting >= MAX_EXPERIENCE_REVOKE_INFLIGHT {
            self.revoke_inflight.fetch_sub(1, Ordering::AcqRel);
            ferroan_diag::refuse(
                ferroan_diag::REGION_EXPERIENCE_REVOKE_INFLIGHT,
                Kind::Hard,
                MAX_EXPERIENCE_REVOKE_INFLIGHT as u64,
                (MAX_EXPERIENCE_REVOKE_INFLIGHT + 1) as u64,
                "experience block",
            );
            tracing::debug!(
                "ferroan-region: {MAX_EXPERIENCE_REVOKE_INFLIGHT} block walks are already \
                 outstanding, so {agent}'s block of {experience} was refused before the \
                 service write and stored nothing"
            );
            return None;
        }
        let inflight = Arc::clone(&self.revoke_inflight);
        Some(Reservation::new(move || {
            inflight.fetch_sub(1, Ordering::AcqRel);
        }))
    }

    /// Q721's `!allow` branch, over the place [`Self::reserve_revoke`] spent before
    /// the block was stored.
    ///
    /// `None` is the three ways the walk did not run: no scene bound, the frame
    /// refusing the post, or the frame having stopped. All three log at debug rather
    /// than turn into an error, and the PUT answers the empty 200 as it always has,
    /// because the pin's own `TryGetScenePresence` (380) answers false for an avatar
    /// that has gone and the walk then does nothing: a block the frame cannot carry
    /// leaves the cache — the state the viewer asked to store — standing, and the
    /// stored block stands with it, so the avatar's next parcel entry or its next
    /// block re-derives 666's intersection and ends the grant that outstands. The
    /// bound is not one of the three any more (FIX A): a block that could not be
    /// carried is refused before the write and never reaches this method.
    ///
    /// [`RevokeWalk::NoLand`] is **not** one of the three (Q721's review FIX 2).
    /// It is the pin's null `land` at 658 and its `NullReferenceException` at
    /// 662, which reaches `SimpleStreamHandler.Handle`'s catch (98-101) and
    /// answers 500 with no body; the caller turns it into that answer and this
    /// method hands it back.
    async fn post_block_revoke(
        &self,
        agent: Uuid,
        experience: Uuid,
        reservation: Reservation,
    ) -> Option<RevokeWalk> {
        let scene = match self.revoke.get() {
            Some(scene) => scene,
            None => {
                tracing::debug!(
                    "ferroan-region: the revoke scene is not bound, so {agent}'s block of \
                     {experience} stored and revoked no script grant"
                );
                return None;
            }
        };
        // The reservation moves into the hop and is not held here: a handler the
        // transport drops takes its place with the request, and the frame gives the
        // place back when it consumes the request (Q721's review FIX B).
        match scene
            .experience_revoke(agent, experience, reservation)
            .await
        {
            Ok(walked) => Some(walked),
            Err(error) => {
                tracing::debug!(
                    "ferroan-region: {agent}'s block of {experience} was not posted to the \
                     frame: {error}"
                );
                None
            }
        }
    }

    /// `CanAcquireExperience` 342–351 over the bound context.
    ///
    /// With no context bound the region cannot ask, and this answers the policy
    /// the pin answers for an agent it refuses: no create on the POST and no
    /// `purchase` key in the answer (306–312, 330–331), so the viewer's Acquire
    /// button stays disabled. [docs/found/Q669.md](../../../docs/found/Q669.md)
    /// records the difference and the binding that closes it.
    ///
    /// The unbound case says so at debug rather than answering silently, because
    /// the name is granted while the handle is not and a region that granted it
    /// has no other way to show why an acquire created nothing. The pin's own
    /// order puts the question before every method (280), so a GET to the name
    /// logs it too, as [`get_metadata`](Self::get_metadata)'s unbound scene read
    /// does; debug is off by default and one line per request costs nothing a
    /// running region would not already pay for the read caps' refusals.
    fn can_acquire(&self, agent: Uuid) -> bool {
        match self.acquire.get() {
            Some(context) => context.permits(agent),
            None => {
                tracing::debug!(
                    "ferroan-region: the acquire gate is not bound, so {agent} is answered the \
                     policy's refusal: no create on the POST and no purchase key"
                );
                false
            }
        }
    }

    /// The capability handler for the region's caps chain.
    pub fn service(self: &Arc<Self>) -> CapService {
        let this = Arc::clone(self);
        Arc::new(move |exchange| {
            let this = Arc::clone(&this);
            Box::pin(async move { this.handle(exchange).await })
        })
    }

    /// One cap's answer. The ten read names are GET handlers at the pin
    /// (`base("GET", path)`), so another method reaches no handler and takes
    /// the 404; an unknown name is not granted and misses the same way. Three
    /// of the write names are not: `RegisterCaps` 141–145 and 161–165 register
    /// `AgentExperiences` and `ExperiencePreferences` through
    /// `RegisterSimpleHandler`, whose listener routes **any** method to them
    /// and whose handlers read the method themselves — `HandleExperiencePreferences`
    /// 169–188 dispatches PUT, GET and DELETE and answers 405 for the rest, and
    /// `HandleAgentExperiences` 278–337 creates on the POST alone and answers
    /// every method the owned list. `UpdateExperience` (150) and `GetMetadata`
    /// (151) are `base("POST", path)`, so a method that is not POST reaches no
    /// handler and takes the 404 with the ten read names.
    async fn handle(&self, exchange: CapExchange) -> CapAnswer {
        if matches!(exchange.name.as_str(), UPDATE_EXPERIENCE | GET_METADATA) {
            if exchange.method != "POST" {
                return CapAnswer::miss();
            }
            return if exchange.name == UPDATE_EXPERIENCE {
                self.update_experience(&exchange).await
            } else {
                self.get_metadata(&exchange).await
            };
        }
        if exchange.name == EXPERIENCE_PREFERENCES {
            return self.experience_preferences(&exchange).await;
        }
        if exchange.name == AGENT_EXPERIENCES {
            return self.agent_experiences(&exchange).await;
        }
        if exchange.method != "GET" {
            return CapAnswer::miss();
        }
        match exchange.name.as_str() {
            GET_EXPERIENCES => self.get_experiences(&exchange),
            GET_ADMIN_EXPERIENCES => self.admin_experiences(&exchange).await,
            GET_CREATOR_EXPERIENCES => self.creator_experiences(&exchange).await,
            GET_EXPERIENCE_INFO => self.experience_info(&exchange).await,
            IS_EXPERIENCE_ADMIN => self.is_experience_admin(&exchange).await,
            IS_EXPERIENCE_CONTRIBUTOR => self.is_experience_contributor(&exchange).await,
            REGION_EXPERIENCES => self.region_experiences(),
            GROUP_EXPERIENCES => self.group_experiences(&exchange).await,
            FIND_EXPERIENCE_BY_NAME => self.find_by_name(&exchange).await,
            EXPERIENCE_QUERY => self.experience_query(&exchange),
            _ => CapAnswer::miss(),
        }
    }

    /// `GetExperiencesGetHandler` 1467–1509 over `GetAllowedExperiences`
    /// 406–421 and `GetBlockedExperiences` 423–438: the agent's blocked and
    /// allowed experiences, read from the connect-time permission cache
    /// (Q644) — the `true` rows in entry order under `experiences`, the
    /// `false` rows in entry order under `blocked`, each an array or
    /// `<undef />`. An agent the cache never saw answers the two empty lists
    /// the pin answers for one (420, 437), whatever the service holds; a
    /// connector the region never opened answers the miss a request to an
    /// unregistered cap path takes, as deviation 1 in
    /// [docs/found/Q643.md](../../../docs/found/Q643.md) records.
    fn get_experiences(&self, exchange: &CapExchange) -> CapAnswer {
        if !self.experience.enabled() {
            return CapAnswer::miss();
        }
        let allowed = self.allowed_experiences(exchange.agent_id);
        let blocked = self.blocked_experiences(exchange.agent_id);
        let mut body = String::from("<llsd><map><key>blocked</key>");
        body.push_str(&uuid_array_or_undef(&blocked));
        body.push_str("<key>experiences</key>");
        body.push_str(&uuid_array_or_undef(&allowed));
        body.push_str("</map></llsd>");
        llsd_reply(GET_EXPERIENCES, body)
    }

    /// `GetExperiencePermission` 355–365: `Allowed` or `Blocked` for the
    /// experience the agent's cache entry holds, `None` for an experience the
    /// entry does not hold and for an agent the cache never saw. The compiled
    /// call side (P4.S5) and the `ExperiencePreferences` GET read this same
    /// answer, which is what the row's "the same agent and experience" asks
    /// for.
    pub fn get_experience_permission(&self, agent: Uuid, experience: Uuid) -> ExperiencePermission {
        self.experience.permission(agent, experience)
    }

    /// `SetExperiencePermissions` 367–387, the service-and-cache half: the
    /// write goes to the service first and the cache takes the new value only
    /// when the service answered `updated`, creating the agent's entry when it
    /// has none. The `!allow` script branch at 377–384 is P5.52a (Q721) and is
    /// not in this method: [`ExperienceCaps::post_block_revoke`] runs it, from
    /// the PUT that calls this, on the `updated` this answers. The cap that calls
    /// this is the `ExperiencePreferences` PUT, Q669's.
    pub async fn set_experience_permissions(
        &self,
        agent: Uuid,
        experience: Uuid,
        allow: bool,
    ) -> Result<bool, ExperienceClientError> {
        self.experience
            .set_permissions(agent, experience, allow)
            .await
    }

    /// `GetAllowedExperiences` 406–421: the `true` rows of the agent's cache
    /// entry, in entry order; the empty list for an agent the cache never saw.
    pub fn allowed_experiences(&self, agent: Uuid) -> Vec<Uuid> {
        self.experience.allowed_experiences(agent)
    }

    /// `GetBlockedExperiences` 423–438: the `false` rows, in entry order; the
    /// empty list for an agent the cache never saw.
    pub fn blocked_experiences(&self, agent: Uuid) -> Vec<Uuid> {
        self.experience.blocked_experiences(agent)
    }

    /// `HandleExperiencePreferences` 169–188: the method dispatch the
    /// `RegisterSimpleHandler` delegate runs. GET answers the agent's
    /// permission for the experience the query names (213–238), PUT stores the
    /// allow or block the body carries (240–271) and DELETE forgets the
    /// experience the query names (190–211); every other method takes the 405
    /// the dispatch default sets (182–186), with no body.
    async fn experience_preferences(&self, exchange: &CapExchange) -> CapAnswer {
        match exchange.method.as_str() {
            "GET" => self.get_experience_preferences(exchange),
            "PUT" => self.put_experience_preferences(exchange).await,
            "DELETE" => self.delete_experience_preferences(exchange).await,
            _ => method_not_allowed(),
        }
    }

    /// `HandlePutExperiencePreferences` 240–271: the viewer's allow or block
    /// write on one experience.
    ///
    /// The body is LLSD XML read from the request stream (242) and cast to a
    /// map; its one key is the experience id, through the same static
    /// `UUID.Parse` the GET's query goes through, and its value is a map whose
    /// `permission` is compared with `"Allow"` ordinally (255). The
    /// `SetExperiencePermissions` 367–387 write runs on what that compare
    /// answered — the service first and the cache on its `true` — and the
    /// answer is built from the `allowed` the body carried and not from the
    /// cache (259–263), so a refused service write still answers the shape the
    /// body asked for.
    ///
    /// Every throw the handler can make reaches `SimpleStreamHandler.Handle`'s
    /// catch, which sets the 500 and writes no body: a body that is not LLSD
    /// XML, a document that is not a map (the cast at 242), a key `UUID.Parse`
    /// rejects (249) and a value that is not a map (the cast at 251). The
    /// `AsString()` at 255 throws nothing — measured over every variant in this
    /// capture's `coercions` — so a wrong-typed `permission` reads as not
    /// allowed. A map whose key count is not one (246) and a map with no
    /// `permission` key (253) write nothing instead — the empty 200 the
    /// handler's `response_bytes` starts as (269–270).
    async fn put_experience_preferences(&self, exchange: &CapExchange) -> CapAnswer {
        if !self.experience.enabled() {
            return CapAnswer::miss();
        }
        // The pin reads the stream whole and caps nothing; the bound is charged
        // before the parse builds a tree from it.
        if exchange.body.len() > MAX_PREFERENCES_BODY {
            return body_bound_refusal(
                EXPERIENCE_PREFERENCES_BODY,
                MAX_PREFERENCES_BODY,
                exchange.body.len(),
                EXPERIENCE_PREFERENCES,
            );
        }
        let Ok(parsed) = from_xml(&exchange.body) else {
            return server_error();
        };
        let Llsd::Map(map) = &parsed else {
            return server_error();
        };
        if map.len() != 1 {
            return llsd_reply(EXPERIENCE_PREFERENCES, String::new());
        }
        let Some((key, value)) = map.iter().next() else {
            // A map of one entry iterates once; the arm keeps the empty answer
            // rather than panicking on an invariant this file does not own.
            return llsd_reply(EXPERIENCE_PREFERENCES, String::new());
        };
        let Some(experience_id) = omv_parse_id(key) else {
            return server_error();
        };
        let Llsd::Map(inner) = value else {
            return server_error();
        };
        let Some(permission) = inner.get("permission") else {
            return llsd_reply(EXPERIENCE_PREFERENCES, String::new());
        };
        // 255: `m["permission"].AsString() == "Allow"` — an ordinal compare, so
        // `"allow"` and `" Allow "` are not it, and a wrong-typed value reads
        // as the empty text rather than throwing (the coercions above).
        let allowed = osd_as_string(permission) == "Allow";
        // Q721's review FIX A: the walk this block owes is reserved **before** the
        // block is stored, because the pin's 382 runs inside
        // `SetExperiencePermissions` and its caller answers after that method
        // returns at 386 — every block the pin confirms has had its walk. A
        // refusal here stores nothing and answers 503, which is Ferroan's own and
        // not the pin's: its queue is unbounded and never meets one. The place is
        // spent for every disallowing body and not only for one the service will
        // store, because `updated` is not known until the write has answered.
        let reservation = if allowed {
            None
        } else {
            match self.reserve_revoke(exchange.agent_id, experience_id) {
                Some(reservation) => Some(reservation),
                None => return service_unavailable(),
            }
        };
        let updated = match self
            .set_experience_permissions(exchange.agent_id, experience_id, allowed)
            .await
        {
            Ok(updated) => updated,
            Err(error) => return service_error(&error),
        };
        // 377-384, Q721's: a block the service stored ends the grants the avatar
        // gave to that Experience. The pin reaches it inside `if(updated)` (370)
        // and after its cache write (372-375), so a `false` the service did not
        // store revokes nothing and the walk reads the row this method just
        // wrote. No answer is owed the viewer for the walk itself — 386's
        // `return updated` reaches 259-263's state document either way — but the
        // walk is **finished** before this method answers (Q721's review FIX 3),
        // which is the pin's own order: 382 is synchronous inside
        // `SetExperiencePermissions` and `BaseHttpServer.cs` 711-717 sends the
        // reply after it returns.
        //
        // `Some` is exactly the disallowing bodies, and exactly those that got a
        // place: the `match` above answered 503 for one that did not. A body the
        // service refused (`updated` false) therefore holds its place for the
        // length of this method and gives it back when the answer is built; the
        // chain below reads the same, since a false `updated` moves nothing and
        // the place goes back at the end of this scope either way.
        if let Some(reservation) = reservation
            && updated
        {
            let walked = self
                .post_block_revoke(exchange.agent_id, experience_id, reservation)
                .await;
            // Q721's review FIX 2: the walk found no land under the avatar and
            // stopped before `ForEachSOG` (668), which is the pin's null `land`
            // at 658 and its `NullReferenceException` at 662. That throw is not
            // caught inside the module — it leaves `SetExperiencePermissions` at
            // 382, past the cache write at 372-375 and the service write at 369,
            // and reaches `SimpleStreamHandler.Handle`'s catch (98-101 at Pin10),
            // which sets the 500 and writes no body. The stored block stands, as
            // it does in the pin, and the avatar's next cause re-derives from it.
            if matches!(walked, Some(RevokeWalk::NoLand)) {
                return server_error();
            }
        }
        let state = if allowed {
            ExperiencePermission::Allowed
        } else {
            ExperiencePermission::Blocked
        };
        llsd_reply(
            EXPERIENCE_PREFERENCES,
            preference_answer(experience_id, state),
        )
    }

    /// `HandleDeleteExperiencePreferences` 190–211: the viewer's forget on one
    /// experience. The id is the whole query text, read the way the GET reads
    /// it — the URL split on the registered path, the part after it stripped of
    /// its leading `?` (194–200) — and a query carrying the path again makes
    /// the split answer three parts, the `if` at 196 is false and the handler
    /// writes nothing (the empty 200 at 209–210).
    ///
    /// `ForgetExperiencePermissions` 389–404 runs on it: the cache read is the
    /// gate, so an agent the cache never saw and an entry that does not hold
    /// the row both post nothing and answer `false`, and a held row writes the
    /// service with `None` — the connector's `forget` (105) — and leaves the
    /// row only on that write's `true` (396–399). The answer is the fixed
    /// document at 204 either way, both arrays `<undef />`.
    async fn delete_experience_preferences(&self, exchange: &CapExchange) -> CapAnswer {
        if !self.experience.enabled() {
            return CapAnswer::miss();
        }
        if exchange.query.contains(&exchange.path) {
            return llsd_reply(EXPERIENCE_PREFERENCES, String::new());
        }
        let Some(experience_id) = omv_parse_id(&exchange.query) else {
            return server_error();
        };
        match self
            .experience
            .forget_permissions(exchange.agent_id, experience_id)
            .await
        {
            Ok(_) => {}
            Err(error) => return service_error(&error),
        }
        // 204's fixed document, byte for byte: both arrays `<undef />`, and
        // the 200 at 210 whether the row was held, forgotten or refused.
        llsd_reply(
            EXPERIENCE_PREFERENCES,
            String::from(
                "<llsd><map><key>blocked</key><undef /><key>experiences</key><undef /></map></llsd>",
            ),
        )
    }

    /// `HandleGetExperiencePreferences` 213–238. The handler reads the
    /// experience id out of the URL itself: it splits `request.Url.ToString()`
    /// on `request.UriPath` and takes what follows as the id text (217–223),
    /// so the id is the whole raw query string, not a `key=value` term. The
    /// split answers two parts exactly when the path occurs once in the URL;
    /// a query that carries the path again makes it three and the handler
    /// writes nothing, answering the empty 200 at 234–237. The id then goes
    /// through the static `UUID.Parse` (223) — the looser rule
    /// [`omv_parse_id`] carries — which throws on a malformed value, and
    /// `SimpleStreamHandler.Handle`'s own catch turns the throw into the 500
    /// with no body the wire carries. The answer is the cache's
    /// ([`get_experience_permission`](Self::get_experience_permission)): an
    /// `<array>` holding the parsed id's `<uuid>` under `blocked` or
    /// `experiences` for `Blocked` or `Allowed`, and `<undef />` inside the
    /// array for `None` (227–231). The id written is the parsed one, so a
    /// compact spelling comes back dashed.
    ///
    /// A connector the region never opened answers the miss the pin's
    /// unregistered path takes, as [`get_experiences`] does (deviation 1);
    /// the cache behind this handler is only ever filled through one.
    fn get_experience_preferences(&self, exchange: &CapExchange) -> CapAnswer {
        if !self.experience.enabled() {
            return CapAnswer::miss();
        }
        if exchange.query.contains(&exchange.path) {
            // The pin's `Split` answers three parts, the `if` at 219 is
            // false and the handler writes nothing: the empty 200.
            return llsd_reply(EXPERIENCE_PREFERENCES, String::new());
        }
        let Some(experience_id) = omv_parse_id(&exchange.query) else {
            // `UUID.Parse` throws on the text; the registered handler's
            // catch answers the 500 with no body.
            return server_error();
        };
        let permission = self.get_experience_permission(exchange.agent_id, experience_id);
        llsd_reply(
            EXPERIENCE_PREFERENCES,
            preference_answer(experience_id, permission),
        )
    }

    /// `HandleAgentExperiences` 278–337, the one URL both of `AgentExperiences`'
    /// methods reach through the `RegisterSimpleHandler` `RegisterCaps`
    /// 141–145 registered.
    ///
    /// `CanAcquireExperience` 342–351 runs first and for every method (280),
    /// and its answer decides two things: whether the POST creates
    /// (284–305) and whether the `purchase` key is in the answer (330–331).
    /// The key's *presence* and not its value is the difference, so a refused
    /// agent's answer stops after `experience_ids` where a permitted one carries
    /// `<key>purchase</key><integer>0</integer>` — the capture holds both, and
    /// nothing at this pin says what reads the key.
    ///
    /// The POST creates a fresh experience owned by the agent — a random public
    /// id, the empty name and `ExperienceFlags.Grid` (291–297), the uniqueness
    /// guard being on the key and not the name — written through
    /// `UpdateExperienceInfo` 514–522. An empty service reply gives the null
    /// the handler logs and continues past (298–304); a call that throws
    /// reaches the connector's `MakeRequest`, which nothing here catches, and
    /// `SimpleStreamHandler.Handle`'s catch answers the 500. A method that is
    /// not the POST creates nothing and takes the GET's answer (282), because
    /// the listener routes every method to a `RegisterSimpleHandler` name.
    ///
    /// The list is `GetAgentExperiences` 440–443 — the experiences the agent
    /// owns, `owner_id = agent` — so a permitted POST's answer carries the
    /// created id beside the agent's own and a refused one's carries the list
    /// unchanged, which the capture records for both.
    async fn agent_experiences(&self, exchange: &CapExchange) -> CapAnswer {
        if !self.experience.enabled() {
            return CapAnswer::miss();
        }
        let can_acquire = self.can_acquire(exchange.agent_id);
        if exchange.method == "POST" && can_acquire {
            let created = ExperienceInfo {
                public_id: Uuid::new_v4(),
                owner_id: exchange.agent_id,
                name: String::new(),
                properties: EXPERIENCE_FLAG_GRID,
                ..Default::default()
            };
            match self.experience.update_experience_info(&created).await {
                Ok(stored) => {
                    // 300–304: the two lines, which carry the policy. A null is
                    // the connector's empty reply, and the answer below runs
                    // either way.
                    if stored.is_some() {
                        tracing::info!(
                            "ferroan-region: [EXPERIENCE]: agent {agent} acquired experience \
                             {id}",
                            agent = exchange.agent_id,
                            id = created.public_id,
                        );
                    } else {
                        tracing::warn!(
                            "ferroan-region: [EXPERIENCE]: agent {agent} acquire failed to \
                             persist (policy unknown: the acquire context is bound with the \
                             region)",
                            agent = exchange.agent_id,
                        );
                    }
                }
                Err(error) => return service_error(&error),
            }
        } else if exchange.method == "POST" {
            // 306–312: the defensive branch. A non-permitted POST creates
            // nothing, because the viewer already keeps its button disabled
            // through the missing `purchase` key.
            tracing::warn!(
                "ferroan-region: [EXPERIENCE]: agent {agent} not permitted to acquire an \
                 experience — no create",
                agent = exchange.agent_id,
            );
        }
        let owned = match self
            .experience
            .get_agent_experiences(exchange.agent_id)
            .await
        {
            Ok(owned) => owned,
            Err(error) => return service_error(&error),
        };
        let mut body = String::from("<llsd><map><key>experience_ids</key>");
        if owned.is_empty() {
            // 318–325: the empty list is `<undef />`, not an empty array.
            body.push_str("<undef />");
        } else {
            body.push_str("<array>");
            for id in &owned {
                body.push_str("<uuid>");
                body.push_str(&id.to_string());
                body.push_str("</uuid>");
                // The list is the service's own and inside the connector's
                // 1 MiB reply bound, but this is the one loop in the cap whose
                // body grows with what the service answers, so the charge is
                // here as the three read loops carry it.
                if let Some(answer) = charge_body(&body, AGENT_EXPERIENCES) {
                    return answer;
                }
            }
            body.push_str("</array>");
        }
        if can_acquire {
            // 327–331: the presence of the key enables the button, and 0 is no
            // cost.
            body.push_str("<key>purchase</key><integer>0</integer>");
        }
        body.push_str("</map></llsd>");
        llsd_reply(AGENT_EXPERIENCES, body)
    }

    /// `UpdateExperiencePostHandler` 1041–1132: the experience profile write.
    ///
    /// `ReadFully` (1520–1537) reads the request stream to its end and the pin
    /// caps nothing, so the bound is charged before the parse; `OSDParser.
    /// Deserialize(read)` (1045) sniffs the format and the cast to `OSDMap`
    /// throws on a document that is not a map. Both throws, and every throw the
    /// coercions below can make, reach the pin's HTTP layer, which answers the
    /// 500 with no body — a handler this class does not catch, unlike the
    /// `SimpleStreamHandler` names.
    ///
    /// The eight reads at 1047–1054 go through `OSDMap`'s indexer, which
    /// answers a key the map does not hold with the base `OSD` rather than
    /// throwing (measured in this capture's `coercions`): `AsString()` is the
    /// empty text and `AsUUID()` and `AsInteger()` the zero of their kind. The
    /// maturity clamp (1056–1058) reads 42 adult and 13 general and every other
    /// value as 21, and the extended metadata (1060–1065) is the HTML-encoded
    /// document the server itself wrote, decoded, parsed and read for its two
    /// keys.
    ///
    /// `GetExperienceInfo(public_id)` at 1067 is the interface's `fetch: false`
    /// default (`IExperienceModule.cs` 20), so the pin reads its 60-second info
    /// cache first; `IsExperienceAdmin` at 1072 resolves the same id again
    /// through `fetch: true` (582). Ferroan holds no info cache and reads the
    /// service once for both — the `coalesced` shape [docs/found/Q643.md]'s
    /// deviation 4 records — and an id the service does not resolve answers the
    /// 500 the pin's null dereference at 1112 gives, because the admin gate
    /// (585–586) is false for an unresolved id and the reply formats the null.
    ///
    /// Inside the gate the name and description are the agent's to write, the
    /// group is the **owner's** alone (1079–1087: an admin who is not the owner
    /// keeps the existing group), `slurl` is written unless the viewer sent the
    /// literal `"last"` (1089–1090), the marketplace and logo are replaced, the
    /// maturity is the clamped one, and the `Disabled` bit is set or cleared
    /// from the body's `properties` while every other bit keeps what the stored
    /// info held (1096–1103). The write's answer replaces the info when it is
    /// not null (1105–1109), and the reply is the same one-map document
    /// `FindExperienceByName` and `GetExperienceInfo` write (1112–1131).
    async fn update_experience(&self, exchange: &CapExchange) -> CapAnswer {
        if !self.experience.enabled() {
            return CapAnswer::miss();
        }
        if exchange.body.len() > MAX_UPDATE_BODY {
            return body_bound_refusal(
                EXPERIENCE_UPDATE_BODY,
                MAX_UPDATE_BODY,
                exchange.body.len(),
                UPDATE_EXPERIENCE,
            );
        }
        let Some(parsed) = parse_body(&exchange.body) else {
            return server_error();
        };
        let Llsd::Map(map) = &parsed else {
            return server_error();
        };
        let public_id = osd_as_uuid(member(map, "public_id"));
        let group_id = osd_as_uuid(member(map, "group_id"));
        let name = osd_as_string(member(map, "name"));
        let description = osd_as_string(member(map, "description"));
        let slurl = osd_as_string(member(map, "slurl"));
        let metadata = osd_as_string(member(map, "extended_metadata"));
        let maturity = match osd_i32(member(map, "maturity")) {
            Ok(maturity) => maturity,
            // `OSDBinary.AsInteger`'s throw below four bytes (1727–1730),
            // which Q616's port carries and this handler does not catch.
            Err(_) => return server_error(),
        };
        let properties = match osd_i32(member(map, "properties")) {
            Ok(properties) => properties,
            Err(_) => return server_error(),
        };
        // 1056–1058: 42 adult, 13 general, everything else mature.
        let maturity = if maturity != 42 && maturity != 13 {
            21
        } else {
            maturity
        };
        // 1060–1065: decode, parse and read the two keys of the document the
        // server's own `HtmlEncode` wrapped. A body that is not LLSD, or is not
        // a map, throws here as it does at 1045.
        let decoded = html_decode(&metadata);
        let Some(extended) = parse_body(decoded.as_bytes()) else {
            return server_error();
        };
        let Llsd::Map(extended) = &extended else {
            return server_error();
        };
        let logo = osd_as_uuid(member(extended, "logo"));
        let marketplace = osd_as_string(member(extended, "marketplace"));

        let infos = match self.experience.get_experience_infos(&[public_id]).await {
            Ok(infos) => infos,
            Err(error) => return service_error(&error),
        };
        // 445–459: the one info, or the null an empty or repeated reply gives.
        let mut info = match (infos.len() == 1).then(|| infos[0].clone()) {
            Some(info) => info,
            // The gate at 1072 is false for an unresolved id (585–586), so the
            // block below is skipped and 1112 formats the null: the pin's null
            // dereference, which its HTTP layer answers with the 500 and no
            // body.
            None => return server_error(),
        };
        if self
            .holds_power(exchange.agent_id, &info, EXPERIENCE_ADMIN)
            .await
        {
            info.name = name;
            info.description = description;
            // 1082–1087: the group field is the owner's alone.
            if group_id != info.group_id && info.owner_id == exchange.agent_id {
                info.group_id = group_id;
            }
            if slurl != "last" {
                info.slurl = slurl;
            }
            info.marketplace = marketplace;
            info.logo = logo;
            info.maturity = maturity;
            if properties & EXPERIENCE_FLAG_DISABLED != 0 {
                info.properties |= EXPERIENCE_FLAG_DISABLED;
            } else {
                info.properties &= !EXPERIENCE_FLAG_DISABLED;
            }
            match self.experience.update_experience_info(&info).await {
                Ok(stored) => {
                    if let Some(updated) = stored {
                        info = updated;
                    }
                }
                Err(error) => return service_error(&error),
            }
        }
        llsd_reply(UPDATE_EXPERIENCE, experience_keys(&info))
    }

    /// `GetMetadataPostHandler` 972–1018: what one task-inventory item's
    /// experience is.
    ///
    /// The body is read whole by `ReadFully` and parsed with
    /// `OSDParser.DeserializeLLSDXml` (974–978) — the XML reader, not the
    /// sniffing `Deserialize` the update handler uses — and cast to a map; a
    /// throw reaches the pin's HTTP layer and answers the 500. Both ids are
    /// read through `TryGetValue` (984, 990), so a missing key leaves the zero
    /// UUID and a present one is `AsUUID()`, the zero for anything that is not
    /// a uuid or a string holding one.
    ///
    /// The handler reads no experience service: it asks the scene for the part
    /// (996) and the part's inventory for the item (1000), and answers
    /// `<llsd><undef/></llsd>` when either is absent (1017) or an
    /// `<llsd><map>` carrying `experience` when the item's `ExperienceID` is
    /// not the zero UUID (1007–1010). An empty map is the answer for an item
    /// with no experience.
    ///
    /// The scene read runs on the frame thread in Ferroan, as every scene read
    /// here does, so a runtime prim and every edit the frame has applied are
    /// visible (D6): the region's startup binds [`FrameMetadataScene`], the
    /// frame-thread read behind [`MetadataScene`], the way it binds
    /// `ObjectMedia`'s scene. Until a binding is in, the answer is the pin's
    /// own for a part or an item the scene does not hold, which is the same
    /// document the two absent cases answer.
    async fn get_metadata(&self, exchange: &CapExchange) -> CapAnswer {
        // The pin's handler reads no service — only the scene — so the gate is
        // not the handler's own but the region's: `RegionLoaded` 98–105 returns
        // before subscribing `OnRegisterCaps` when the scene holds no
        // `IExperienceService`, so the pin registers the name at all only with a
        // connector, and Ferroan grants on `Enabled` alone (deviation 1 in
        // [docs/found/Q643.md](../../../docs/found/Q643.md)). Answering the miss
        // with the connector off is therefore the pin's own answer for this
        // request, and answering it the scene's would be an answer the pin never
        // gives. Every other name in this file gates the same way.
        if !self.experience.enabled() {
            return CapAnswer::miss();
        }
        if exchange.body.len() > MAX_METADATA_BODY {
            return body_bound_refusal(
                EXPERIENCE_METADATA_BODY,
                MAX_METADATA_BODY,
                exchange.body.len(),
                GET_METADATA,
            );
        }
        let Ok(parsed) = from_xml(&exchange.body) else {
            return server_error();
        };
        let Llsd::Map(map) = &parsed else {
            return server_error();
        };
        let object_id = map.get("object-id").map_or(Uuid::nil(), osd_as_uuid);
        let item_id = map.get("item-id").map_or(Uuid::nil(), osd_as_uuid);
        let Some(scene) = self.metadata.get() else {
            tracing::debug!(
                "ferroan-region: the GetMetadata scene read is not bound, so this answers the \
                 absent-part document"
            );
            return llsd_reply(GET_METADATA, metadata_undef());
        };
        match scene.item_experience(object_id, item_id).await {
            MetadataItem::Missing => llsd_reply(GET_METADATA, metadata_undef()),
            MetadataItem::Experience(experience) => {
                let mut body = String::from("<llsd><map>");
                if experience != Uuid::nil() {
                    body.push_str("<key>experience</key>");
                    body.push_str(&format!("<uuid>{experience}</uuid>"));
                }
                body.push_str("</map></llsd>");
                llsd_reply(GET_METADATA, body)
            }
        }
    }

    /// `IsExperienceAdmin` 580–604's and `IsExperienceContributor` 606–630's
    /// predicate over one resolved info, which differ only in the bit: the
    /// owner, or a group the agent holds `bit` on. The zero agent and an
    /// unresolved id are answered false here (585–586) and by the two caps' own
    /// paths alike.
    ///
    /// The group powers come from [`GroupsClient::memberships`], the same
    /// groups-service rows the two `IsExperience*` caps read, where the pin
    /// reads `presence.ControllingClient.GetGroupPowers(info.group_id)` (595,
    /// 621) — a connect-time client cache that cannot fail. A read failure
    /// degrades to the false the pin answers for an agent with no groups, and
    /// the log says which of the two it was, as deviation 8 in
    /// [docs/found/Q643.md](../../../docs/found/Q643.md) records.
    async fn holds_power(&self, agent: Uuid, info: &ExperienceInfo, bit: u64) -> bool {
        if agent == Uuid::nil() {
            return false;
        }
        if info.owner_id == agent {
            return true;
        }
        if info.group_id == Uuid::nil() {
            return false;
        }
        let powers = self
            .groups
            .memberships(agent)
            .await
            .unwrap_or_else(|error| {
                tracing::warn!(
                    "ferroan-region: the groups read for {agent} failed and this cap answered \
                 as if the agent held no powers: {error}"
                );
                std::collections::BTreeMap::new()
            });
        powers
            .get(&info.group_id)
            .is_some_and(|value| value & bit != 0)
    }

    /// `GetAdminExperiencesGetHandler` 1417–1442 over
    /// `GetAdminExperiences` 524–550: the experiences the agent owns, joined
    /// with those of every group whose powers carry `ExperienceAdmin`.
    async fn admin_experiences(&self, exchange: &CapExchange) -> CapAnswer {
        match self
            .owned_plus_group_powers(exchange.agent_id, EXPERIENCE_ADMIN)
            .await
        {
            Ok(ids) => {
                let mut body = String::from("<llsd><map><key>experience_ids</key>");
                body.push_str(&uuid_array_or_undef(&ids));
                body.push_str("</map></llsd>");
                llsd_reply(GET_ADMIN_EXPERIENCES, body)
            }
            Err(error) => service_error(&error),
        }
    }

    /// `GetCreatorExperiencesGetHandler` 1370–1395 over
    /// `GetConributorExperiences` 552–578: the same join on
    /// `ExperienceCreator`.
    async fn creator_experiences(&self, exchange: &CapExchange) -> CapAnswer {
        match self
            .owned_plus_group_powers(exchange.agent_id, EXPERIENCE_CREATOR)
            .await
        {
            Ok(ids) => {
                let mut body = String::from("<llsd><map><key>experience_ids</key>");
                body.push_str(&uuid_array_or_undef(&ids));
                body.push_str("</map></llsd>");
                llsd_reply(GET_CREATOR_EXPERIENCES, body)
            }
            Err(error) => service_error(&error),
        }
    }

    /// `GetAgentExperiences` (440–443) joined with `GetExperiencesForGroups`
    /// (288–315) over the groups whose powers carry `bit`, as
    /// `GetAdminExperiences` 524–550 and `GetConributorExperiences` 552–578 do.
    /// The pin gates the group read on a scene presence; a caps requester is a
    /// seated agent, so the gate is always open here and the powers come from
    /// the groups service the pin's `m_groupPowers` is filled from. The union
    /// is `List.Union`'s: distinct, the owned ids in their order first, then
    /// each group experience not already present in the groups' order.
    async fn owned_plus_group_powers(
        &self,
        agent: Uuid,
        bit: u64,
    ) -> Result<Vec<Uuid>, ExperienceClientError> {
        let owned = self.experience.get_agent_experiences(agent).await?;
        // As in `is_experience_of`: the pin reads `presence.ControllingClient`'s
        // connect-time power cache (535 for the admin join, 563 for the
        // creator), which cannot fail, and a groups-service failure here
        // degrades to the empty group list the pin answers for an agent it
        // holds no powers for. Deviation 8 in `docs/found/Q643.md` records the
        // difference, and the log records which of the two this was: a failure
        // says so rather than passing for an agent that really holds no groups.
        let powers = self
            .groups
            .memberships(agent)
            .await
            .unwrap_or_else(|error| {
                tracing::warn!(
                    "ferroan-region: the groups read for {agent} failed and this cap \
                 answered as if the agent held no groups: {error}"
                );
                std::collections::BTreeMap::new()
            });
        let groups: Vec<Uuid> = powers
            .iter()
            .filter(|(_, value)| *value & bit != 0)
            .map(|(group, _)| *group)
            .collect();
        if groups.is_empty() {
            return Ok(owned);
        }
        let fetched = self.experience.get_experiences_for_groups(&groups).await?;
        Ok(union(&owned, &fetched))
    }

    /// `GetExperienceInfoGetHandler` 1304–1348: one map per requested
    /// `public_id`, in the request's order, a missing id contributing nothing.
    /// Each id goes through the static `UUID.Parse` (1316), which throws on a
    /// malformed value — the pin answers the throw and writes nothing, so one
    /// bad id refuses the whole reply here. The pin resolves each id through
    /// `GetExperienceInfo(id, fetch: false)` 445–459, one service read apiece
    /// behind a 60 second cache; Ferroan has no cache and reads every requested
    /// id in one `GetExperienceInfos`, which answers the same infos for the
    /// same service data.
    async fn experience_info(&self, exchange: &CapExchange) -> CapAnswer {
        let query = match parse_query(&exchange.query) {
            Ok(query) => query,
            Err(answer) => return answer,
        };
        let raw_ids: Vec<&str> = query.get_values("public_id");
        let mut ids = Vec::with_capacity(raw_ids.len());
        for raw in &raw_ids {
            // `UUID.Parse` throws where `omv_parse_id` answers `None`.
            match omv_parse_id(raw) {
                Some(id) => ids.push(id),
                None => return server_error(),
            }
        }
        let infos = match self.experience.get_experience_infos(&ids).await {
            Ok(infos) => infos,
            Err(error) => return service_error(&error),
        };
        // `GetExperienceInfo(id, false)` answers the one info the service
        // returns for that id, or null; a map is written per non-null. The
        // charge runs per map: `parse_query` keeps every repeated key, so
        // 4096 terms naming one resolved id write the same map 4096 times and
        // the body must not be allowed to grow past the bound before it is
        // read ([`charge_body`]).
        let mut body =
            String::from("<?xml version=\"1.0\" ?><llsd><map><key>experience_keys</key><array>");
        for id in &ids {
            if let Some(info) = infos.iter().find(|info| &info.public_id == id) {
                body.push_str(&experience_map(info));
                if let Some(answer) = charge_body(&body, GET_EXPERIENCE_INFO) {
                    return answer;
                }
            }
        }
        body.push_str("</array></map></llsd>");
        llsd_reply(GET_EXPERIENCE_INFO, body)
    }

    /// `IsExperienceAdminGetHandler` 1190–1206 over `IsExperienceAdmin`
    /// 580–604: true for the owner, or for an agent holding
    /// `ExperienceAdmin` on the experience's group; false for an unresolved
    /// experience, the zero agent, or neither.
    async fn is_experience_admin(&self, exchange: &CapExchange) -> CapAnswer {
        match self.is_experience_of(exchange, EXPERIENCE_ADMIN).await {
            Ok(status) => status_answer(IS_EXPERIENCE_ADMIN, status),
            Err(error) => error,
        }
    }

    /// `IsExperienceContributorGetHandler` 1154–1170 over
    /// `IsExperienceContributor` 606–630: the same on `ExperienceCreator`.
    async fn is_experience_contributor(&self, exchange: &CapExchange) -> CapAnswer {
        match self.is_experience_of(exchange, EXPERIENCE_CREATOR).await {
            Ok(status) => status_answer(IS_EXPERIENCE_CONTRIBUTOR, status),
            Err(error) => error,
        }
    }

    /// `IsExperienceAdmin` 580–604 and `IsExperienceContributor` 606–630, which
    /// differ only in the power bit. The handler reads `experience_id` through
    /// `UUID.TryParse` (1161, 1197) and answers false when the key is absent or
    /// the value does not parse; the module then resolves the experience with
    /// `GetExperienceInfo(id, fetch: true)` (582, 608), an unresolved experience
    /// or the zero agent answering false, the owner answering true, and a
    /// non-zero group answering true only when the agent holds `bit` on it.
    ///
    /// Neither the handler (1190–1204, 1154–1170) nor the module method
    /// catches, so a service throw reaches the pin's HTTP layer and answers its
    /// 500. A read failure here answers the same through [`service_error`], and
    /// a disabled connector the 404 a request to an unregistered cap path
    /// takes — the pin registers nothing at all without one
    /// ([`enabled`](crate::experience_caps::enabled) and deviation 1 in
    /// `docs/found/Q643.md`). Answering `false` instead would have turned a
    /// service failure into a 200 that says the agent is not an admin.
    async fn is_experience_of(&self, exchange: &CapExchange, bit: u64) -> Result<bool, CapAnswer> {
        let agent = exchange.agent_id;
        let query = parse_query(&exchange.query)?;
        let Some(raw) = query.get("experience_id") else {
            return Ok(false);
        };
        let Some(experience_id) = omv_try_parse_id(&raw) else {
            return Ok(false);
        };
        let infos = match self.experience.get_experience_infos(&[experience_id]).await {
            Ok(infos) => infos,
            Err(error) => return Err(service_error(&error)),
        };
        // `GetExperienceInfo(id, true)` answers the one info or null (452–458).
        let Some(info) = (infos.len() == 1).then(|| infos[0].clone()) else {
            return Ok(false);
        };
        // The nil-agent, owner and group arms and the groups read are
        // `holds_power`'s, which Q669's `UpdateExperience` gate asks with the
        // admin bit and these two caps with theirs.
        Ok(self.holds_power(agent, &info, bit).await)
    }

    /// `RegionExperiencesGetHandler` 1228–1283: the estate's allowed, blocked
    /// and key lists, the empty default uuid, and `disabled` as `<undef />`.
    /// The three lists come from `RegionInfo.EstateSettings`
    /// (`GetEstateAllowedExperiences` 632–635, `GetEstateKeyExperiences`
    /// 637–640, `GetEstateBlockedExperiences` 642–645); P5.16d (Q720) stores
    /// them and P5.54 (Q722) reads them into the cap, so until then the estate
    /// is empty and every list is `<undef />`, the shape the pin writes for an
    /// estate that stores none.
    fn region_experiences(&self) -> CapAnswer {
        let mut body = String::from("<llsd><map><key>allowed</key>");
        body.push_str(&uuid_array_or_undef(&[]));
        body.push_str("<key>blocked</key>");
        body.push_str(&uuid_array_or_undef(&[]));
        body.push_str("<key>default</key><uuid /><key>disabled</key><undef /><key>trusted</key>");
        body.push_str(&uuid_array_or_undef(&[]));
        body.push_str("</map></llsd>");
        llsd_reply(REGION_EXPERIENCES, body)
    }

    /// `GroupExperiencesGetHandler` 928–947: the experiences a group holds.
    /// The handler reads the group id from `httpRequest.Query[""]` (932–934),
    /// and `OSHttpRequest.BuildQueryHashtable` puts every empty or null key in
    /// `QueryFlags`, never in `Query` — so `Query.ContainsKey("")` is false for
    /// every query string `HttpUtility.ParseQueryString` can produce
    /// (`?=guid` and `?guid` both land in `QueryFlags`), and the pin answers the
    /// empty array for any request. Ferroan reproduces that: the array is
    /// always empty and `GetGroupExperiences` is never reached.
    /// [docs/found/Q643.md](../../../docs/found/Q643.md) records the reading and
    /// [TB392](../../../docs/tranquillity-bugs/tb392-the-cap-answers-the-empty-array.md)
    /// the defect.
    async fn group_experiences(&self, _exchange: &CapExchange) -> CapAnswer {
        let body = String::from("<llsd><map><key>experience_ids</key><array></array></map></llsd>");
        llsd_reply(GROUP_EXPERIENCES, body)
    }

    /// `FindExperienceByNameGetHandler` 790–854: the experiences whose name
    /// matches, paged. `page` is 1-based and clamped to 1, `page_size` defaults
    /// to 30 and is 30 when it does not parse or is not positive, and the data
    /// layer returns every match (no SQL `LIMIT`), so the handler pages over the
    /// full set. `next_page_url` and `previous_page_url` are emitted on the
    /// presence of the key alone and carry real re-query URLs.
    async fn find_by_name(&self, exchange: &CapExchange) -> CapAnswer {
        let query = match parse_query(&exchange.query) {
            Ok(query) => query,
            Err(answer) => return answer,
        };
        let search = query.get("query").unwrap_or_default();
        // `int.TryParse` 802–803: a value that does not parse leaves the out
        // parameter at 0, and `page_size` falls back to 30 when it does not
        // parse or is not positive. The parse is the repository's pin-exact
        // `ferroan_services::parse_i32`, not `str::trim()` and a digit scan:
        // .NET's integer parsers strip U+0009–U+000D and U+0020 and nothing
        // else, and accept trailing NULs, so a value padded with U+0085 or
        // another character of the Unicode whitespace set fails to parse at the
        // pin and parses here, and `"2\0"` is page 2 at the pin and a failed
        // parse here. The capture's three padded rows record both directions.
        // The arithmetic below is the pin's unchecked `int` arithmetic; a
        // crafted page or page_size wraps it, so the wraps are explicit and the
        // loop is clamped to the result range rather than indexing where the
        // pin would throw.
        let page = query
            .get("page")
            .and_then(|text| parse_i32(&text))
            .unwrap_or(0);
        let page = if page < 1 { 1 } else { page };
        let parsed_size = query.get("page_size").and_then(|text| parse_i32(&text));
        let page_size = match parsed_size {
            Some(size) if size > 0 => size,
            _ => 30,
        };
        let results = match self.experience.find_experiences_by_name(&search).await {
            Ok(results) => results,
            Err(error) => return service_error(&error),
        };
        let total = results.len() as i64;
        let page_i = page as i64;
        let size_i = page_size as i64;
        // The pin's `int` arithmetic is unchecked, so a crafted `page` or
        // `page_size` wraps `start`/`end` and its `results[i]` then indexes
        // out of range and throws. These are i64, so the product cannot wrap;
        // the window is clamped into the result instead of panicking, which is
        // the recorded divergence for that input.
        let start = (page_i - 1).saturating_mul(size_i);
        let end = start.saturating_add(size_i).min(total);
        let has_next = total > page_i.saturating_mul(size_i);
        let from = start.clamp(0, total);
        let to = end.clamp(from, total);
        let mut body =
            String::from("<?xml version=\"1.0\" ?><llsd><map><key>experience_keys</key><array>");
        // The window is the service's rows clamped into the result, and a
        // crafted `page_size` widens it to every match, so the loop writes one
        // map per row with the body's growth charged per map
        // ([`charge_body`]); the two page urls below are bounded by the query
        // bound and the final check reads them with the rest.
        for info in &results[from as usize..to as usize] {
            body.push_str(&experience_map(info));
            if let Some(answer) = charge_body(&body, FIND_EXPERIENCE_BY_NAME) {
                return answer;
            }
        }
        body.push_str("</array>");
        if has_next {
            body.push_str(&page_url_key(
                &exchange.path,
                &search,
                "next_page_url",
                page_i + 1,
                size_i,
            ));
        }
        if page_i > 1 {
            body.push_str(&page_url_key(
                &exchange.path,
                &search,
                "previous_page_url",
                page_i - 1,
                size_i,
            ));
        }
        body.push_str("</map></llsd>");
        llsd_reply(FIND_EXPERIENCE_BY_NAME, body)
    }

    /// `ExperienceQueryGetHandler` 888–906: the documented no-op. SL calls this
    /// to learn which queried experiences may still inject a per-agent
    /// ENVIRONMENT on the agent's parcel; Tranquillity's per-agent EEP is
    /// stubbed, so no injection exists to police and every queried experience
    /// is answered `true`, so the viewer clears nothing. Each `experiences`
    /// value is split on `,`, trimmed with `String.Trim`, and read with
    /// `UUID.TryParse` (899); a value that does not parse contributes no key.
    fn experience_query(&self, exchange: &CapExchange) -> CapAnswer {
        let query = match parse_query(&exchange.query) {
            Ok(query) => query,
            Err(answer) => return answer,
        };
        let mut body =
            String::from("<?xml version=\"1.0\" ?><llsd><map><key>experiences</key><map>");
        if let Some(csv) = query.get("experiences") {
            for part in csv.split(',') {
                // `part.Trim()` then `UUID.TryParse`, which trims U+0020 only.
                if let Some(id) = omv_try_parse_id(part.trim()) {
                    body.push_str("<key>");
                    body.push_str(&id.to_string());
                    body.push_str("</key><boolean>true</boolean>");
                    // The CSV is bounded only by the query bound, so a long one
                    // writes one key per parsed id and the body is charged as it
                    // grows, as the two row loops are ([`charge_body`]).
                    if let Some(answer) = charge_body(&body, EXPERIENCE_QUERY) {
                        return answer;
                    }
                }
            }
        }
        body.push_str("</map></map></llsd>");
        llsd_reply(EXPERIENCE_QUERY, body)
    }
}

/// `List.Union`: distinct elements, the first sequence's order, then each
/// element of the second not already present in the second's order. The pin's
/// `experiences.Union(fetched_groups)` (549, 577) over a `List<UUID>` and a
/// `UUID[]`; a duplicate inside the owned list keeps its first place and drops
/// later copies, as the probe of `Enumerable.Union` records.
fn union(first: &[Uuid], second: &[Uuid]) -> Vec<Uuid> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::with_capacity(first.len() + second.len());
    for id in first.iter().chain(second.iter()) {
        if seen.insert(*id) {
            out.push(*id);
        }
    }
    out
}

/// `<array>` of one `<uuid>` per id, or `<undef />` when empty — the shape
/// `GetExperiencesGetHandler` 1476–1504, `GetAdminExperiencesGetHandler`
/// 1425–1437, `GetCreatorExperiencesGetHandler` 1378–1390 and
/// `RegionExperiencesGetHandler` 1237–1278 write for a list.
fn uuid_array_or_undef(ids: &[Uuid]) -> String {
    if ids.is_empty() {
        return "<undef />".to_owned();
    }
    let mut out = String::from("<array>");
    for id in ids {
        out.push_str("<uuid>");
        out.push_str(&id.to_string());
        out.push_str("</uuid>");
    }
    out.push_str("</array>");
    out
}

/// One experience's map, the piece `GetExperienceInfoGetHandler` 1329–1341 and
/// `FindExperienceByNameGetHandler` 823–835 format identically: `quota` is the
/// hardcoded 128 and `expiration` the hardcoded 600, `description`, `name` and
/// `slurl` go in raw (the pin escapes none of them, so a `<` in a name breaks
/// the document exactly as it does at the pin), and `extended_metadata` is the
/// logo-and-marketplace document `HttpUtility.HtmlEncode` wraps. An empty
/// marketplace writes `<string />` (1327).
fn experience_map(info: &ExperienceInfo) -> String {
    let marketplace = if info.marketplace.is_empty() {
        "<string />".to_owned()
    } else {
        format!("<string>{}</string>", info.marketplace)
    };
    let extended_meta = format!(
        "<llsd><map><key>logo</key><uuid>{logo}</uuid><key>marketplace</key>{marketplace}</map></llsd>",
        logo = info.logo,
    );
    format!(
        "<map><key>public_id</key><uuid>{public_id}</uuid>\
         <key>description</key><string>{description}</string>\
         <key>name</key><string>{name}</string>\
         <key>quota</key><integer>128</integer>\
         <key>slurl</key><string>{slurl}</string>\
         <key>maturity</key><integer>{maturity}</integer>\
         <key>expiration</key><integer>600</integer>\
         <key>extended_metadata</key><string>{extended}</string>\
         <key>group_id</key><uuid>{group_id}</uuid>\
         <key>properties</key><integer>{properties}</integer>\
         <key>agent_id</key><uuid>{owner_id}</uuid></map>",
        public_id = info.public_id,
        description = info.description,
        name = info.name,
        slurl = info.slurl,
        maturity = info.maturity,
        extended = html_encode(&extended_meta),
        group_id = info.group_id,
        properties = info.properties,
        owner_id = info.owner_id,
    )
}

/// `OSDMap`'s indexer (251, 986 and 1047–1054): a key the map does not hold
/// answers the base `OSD`, measured in this capture's `coercions` as type
/// `OpenMetaverse.StructuredData.OSD` with `AsString()` the empty text and
/// `AsUUID()` and `AsInteger()` the zero of their kind. [`Llsd::Undef`] is that
/// variant here, and the three coercions read it the same way, so a missing key
/// is not a throw and needs no arm of its own at each call.
fn member<'a>(map: &'a ferroan_llsd::Map, key: &str) -> &'a Llsd {
    static UNDEF: Llsd = Llsd::Undef;
    map.get(key).unwrap_or(&UNDEF)
}

/// `OSD.AsUUID()` (1047–1048, 986, 992 and 1064), measured in this capture's
/// `coercions`: a uuid variant is its own id, a string is
/// [`omv_try_parse_id`]'s `UUID.TryParse` acceptance — U+0020 trimmed at both
/// ends, 32 or 36 characters, the hex body parsing — and everything else, the
/// zero of them included, answers the nil UUID. Nothing throws, so a body
/// carrying a wrong-typed id reads as an experience the service does not know
/// rather than as a fault.
///
/// `pub(crate)` because the build window's three cost caps read their ids
/// through the same rule and it must not be written twice:
/// [`object_costs`](crate::object_costs)'s `object_ids[i].AsUUID()` at
/// `BunchOfCaps.cs` 1489, 1535 and 1903 is this conversion, and the review's
/// Q919 finding 4 measured what a 16-byte binary element answers there — the
/// nil id, as here, and not the id its bytes spell
/// ([`Llsd::as_uuid`](ferroan_llsd::Llsd::as_uuid) reads a binary of 16 bytes
/// as one, which is the old crate's rule and not the pin's).
pub(crate) fn osd_as_uuid(value: &Llsd) -> Uuid {
    match value {
        Llsd::Uuid(id) => *id,
        Llsd::String(text) => omv_try_parse_id(text).unwrap_or_default(),
        _ => Uuid::nil(),
    }
}

/// `OSD.AsString()` (255 and 1049–1052), measured in this capture's
/// `coercions` over every variant the pin's parsers produce: [`Llsd::to_osd_string`]
/// is that conversion — the text of a string or a uri, the decimal of an
/// integer, [`ferroan_llsd::format_real`]'s real, `1` and `0` for a boolean,
/// the dashed uuid, the date's own text and the base64 of a binary — and the
/// empty text for an undef, an array, a map and the base `OSD` a missing key
/// answers. Nothing throws, so the PUT's `"Allow"` compare reads a wrong-typed
/// `permission` as not-allowed rather than as a fault.
fn osd_as_string(value: &Llsd) -> String {
    value.to_osd_string()
}

/// `HttpUtility.HtmlDecode` (1060), the inverse of the
/// [`html_encode`](crate::lsl_http::html_encode) the server's own replies wrap
/// `extended_metadata` in, which is what the viewer sends back. The numeric
/// forms and the entities the encoder emits are decoded; the rest of .NET's
/// named-entity table is not, and [docs/found/Q669.md](../../../docs/found/Q669.md)
/// records the boundary the capture measures.
fn html_decode(text: &str) -> String {
    if !text.contains('&') {
        return text.to_owned();
    }
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] != b'&' {
            let start = index;
            while index < bytes.len() && bytes[index] != b'&' {
                index += 1;
            }
            out.push_str(&text[start..index]);
            continue;
        }
        // The `&` at `index`: read the entity candidate up to its `;` — but a
        // candidate is cut by the next `&` before its `;`, measured off the pin
        // at the shared framework's `System.Web.HttpUtility`: `&&amp;` answers
        // `&&`, and `&` + a run of fillers + `&amp;` answers the run as text
        // and the nested entity decoded at every filler the probe measured.
        // [docs/found/Q669.md](../../../docs/found/Q669.md) carries the probe,
        // its controls and the bounded-window repair this replaced, which
        // swallowed a nested entity wherever the window held the `;`. A cut
        // candidate — and one with no `;` in the body at all — leaves the `&`
        // as literal text and resumes the scan at the next byte. The cut is
        // also the cost bound the window stood in for: every candidate walk
        // stops at the next `&` or `;`, so a run of `&` with no `;` in it costs
        // one step per `&` and not one walk of the whole remainder, and a body
        // at `region.experience-update-body`'s 1 MiB of a few hundred thousand
        // `&` is linear here where the unbounded first pass was square. A
        // candidate's length is `decode_entity`'s to decide: its table and its
        // eight-digit rule refuse every long one without examining it.
        let end = match bytes[index + 1..]
            .iter()
            .position(|byte| *byte == b';' || *byte == b'&')
        {
            Some(offset) if bytes[index + 1 + offset] == b';' => index + 1 + offset + 1,
            _ => {
                out.push('&');
                index += 1;
                continue;
            }
        };
        let entity = &text[index + 1..end - 1];
        match decode_entity(entity) {
            Some(decoded) => {
                out.push_str(&decoded);
                index = end;
            }
            // An entity this decode does not know stays as the pin's own
            // `HtmlDecode` leaves an unknown one: the text itself.
            None => {
                out.push_str(&text[index..end]);
                index = end;
            }
        }
    }
    out
}

/// The entities [`html_decode`] decodes: the five `HttpUtility.HtmlEncode`
/// writes, `&apos;`, `&nbsp;` and the two numeric forms. A numeric form outside
/// the scalar-value range, or not a number at all, is not decoded — the pin
/// leaves what it cannot decode as it stands, and so does this.
///
/// The table is the one the capture measures and no more. .NET's
/// `HttpUtility.HtmlDecode` reads the whole HTML entity set, which is some two
/// thousand names, and this crate does not port it: [docs/found/Q669.md] records
/// the boundary and the one name the capture added beyond the encoder's own five.
/// A request carrying a name outside this table is decoded differently from the
/// pin — the name stays as text here where the pin answers its character — and
/// the row that would show it is the capture's `HtmlDecode nbsp` until `nbsp`
/// joined the table, and nothing else is measured.
fn decode_entity(entity: &str) -> Option<String> {
    let decoded = match entity {
        "amp" => "&".to_owned(),
        "lt" => "<".to_owned(),
        "gt" => ">".to_owned(),
        "quot" => "\"".to_owned(),
        "apos" => "'".to_owned(),
        // `HttpUtility.HtmlDecode` answers U+00A0 for it, which the capture's
        // `HtmlDecode nbsp` row measures and which the encoder never writes.
        "nbsp" => "\u{a0}".to_owned(),
        "#39" => "'".to_owned(),
        _ => {
            let (radix, digits) = entity
                .strip_prefix("#x")
                .map(|digits| (16_u32, digits))
                .or_else(|| entity.strip_prefix("#X").map(|digits| (16_u32, digits)))
                .or_else(|| entity.strip_prefix('#').map(|digits| (10_u32, digits)))?;
            if digits.is_empty() || digits.len() > 8 {
                return None;
            }
            let value = u32::from_str_radix(digits, radix).ok()?;
            let ch = char::from_u32(value)?;
            ch.to_string()
        }
    };
    Some(decoded)
}

/// The refusal a request-body bound answers: the bound reported and the bad
/// request with an empty body, as [`reply_bound_refusal`] answers the reply's
/// and [`object_media`](crate::object_media)'s own refusals do. The charge is
/// before the parse that would build a tree from the bytes.
fn body_bound_refusal(id: &'static str, limit: usize, observed: usize, route: &str) -> CapAnswer {
    ferroan_diag::refuse(id, Kind::Hard, limit as u64, observed as u64, route);
    bad_request()
}

/// The two arrays 227–231 (GET) and 259–263 (PUT) write: the id under
/// `blocked` when the permission is `Blocked` and under `experiences` when it is
/// `Allowed`, and `<undef />` inside the other array. The PUT builds it from the
/// `allowed` its body carried and not from the cache, so a refused service write
/// still answers the shape the body asked for.
fn preference_answer(experience: Uuid, permission: ExperiencePermission) -> String {
    let blocked = if permission == ExperiencePermission::Blocked {
        format!("<uuid>{experience}</uuid>")
    } else {
        "<undef />".to_owned()
    };
    let allowed = if permission == ExperiencePermission::Allowed {
        format!("<uuid>{experience}</uuid>")
    } else {
        "<undef />".to_owned()
    };
    format!(
        "<llsd><map><key>blocked</key><array>{blocked}</array><key>experiences</key><array>{allowed}</array></map></llsd>"
    )
}

/// 1112–1131: the update handler's answer, the same
/// [`experience_map`] piece `FindExperienceByName` and `GetExperienceInfo`
/// write inside `experience_keys`.
fn experience_keys(info: &ExperienceInfo) -> String {
    format!(
        "<llsd><map><key>experience_keys</key><array>{}</array></map></llsd>",
        experience_map(info)
    )
}

/// 1017: the document the `GetMetadata` handler answers when the scene holds
/// neither the part nor the item — and, until its scene read is bound, every
/// request this cap answers.
fn metadata_undef() -> String {
    "<llsd><undef/></llsd>".to_owned()
}

/// `PageUrl` 856–860 and the `HtmlEncode` that wraps it (846, 849): the
/// re-query URL the page buttons carry, on the presence of the key alone. The
/// caller names the key (`next_page_url` for `page + 1`, `previous_page_url`
/// for `page - 1`) and the page the URL carries.
fn page_url_key(path: &str, search: &str, key: &str, page: i64, page_size: i64) -> String {
    let url = format!(
        "{path}?page={page}&page_size={page_size}&query={}",
        escape_data_string(search),
    );
    format!("<key>{key}</key><string>{}</string>", html_encode(&url))
}

/// `Uri.EscapeDataString`: the unreserved set `A-Z a-z 0-9 - _ . ~` passes
/// through and every other UTF-8 byte becomes `%XX` in uppercase hex. The same
/// rule `crates/ferroan-scripting`'s `llEscapeURL` ports; it is not reachable
/// from this crate (the `functions` module is private), so the cap carries its
/// own copy.
fn escape_data_string(text: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::with_capacity(text.len());
    for &byte in text.as_bytes() {
        let keep = byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~');
        if keep {
            out.push(byte as char);
        } else {
            out.push('%');
            out.push(HEX[(byte >> 4) as usize] as char);
            out.push(HEX[(byte & 0x0f) as usize] as char);
        }
    }
    out
}

/// `<?xml version="1.0" ?><llsd><map><key>status</key><boolean>…</boolean></map></llsd>`,
/// the two `IsExperience*` handlers' whole answer (1167, 1203).
fn status_answer(name: &str, status: bool) -> CapAnswer {
    let body = format!(
        "<?xml version=\"1.0\" ?><llsd><map><key>status</key><boolean>{}</boolean></map></llsd>",
        if status { "true" } else { "false" }
    );
    llsd_reply(name, body)
}

/// The refusal the reply bound answers: this limit reported and the bad request
/// with an empty body. Both the charge inside a growing loop ([`charge_body`])
/// and the final check in [`llsd_reply`] answer it, so the two report the same
/// id with the same count and the same status.
fn reply_bound_refusal(name: &str, observed: usize) -> CapAnswer {
    ferroan_diag::refuse(
        EXPERIENCE_LLSD,
        Kind::Hard,
        MAX_LLSD as u64,
        observed as u64,
        name,
    );
    bad_request()
}

/// Charges the reply bound as a growing body crosses it, and answers the
/// refusal when it has. The three loops whose body grows with what a request or
/// the service names call this per piece they write. `GetExperienceInfo` writes
/// one map per requested `public_id` and repeats are kept, so a query at
/// [`MAX_QUERY_FIELDS`] terms naming one resolved id multiplied the service's
/// row — already inside the connector's 1 MiB — by up to 4096 before
/// [`llsd_reply`] ever looked at the body's length; `FindExperienceByName`
/// pages over every match in the window a crafted `page_size` widens; and
/// `ExperienceQuery` writes one key per id that parses out of an `experiences`
/// value bounded only by the query bound. A body inside the bound is built
/// exactly as before and the refusal a body past it gets is exactly the one the
/// final check answers; only the point at which the bound is read moves,
/// earlier. [`String::len`] is O(1), so the charge costs nothing per piece.
fn charge_body(body: &str, name: &str) -> Option<CapAnswer> {
    if body.len() > MAX_LLSD {
        Some(reply_bound_refusal(name, body.len()))
    } else {
        None
    }
}

/// The answer one read cap gives: the body under the reply bound, else the
/// refusal. The bound is checked on the serialised reply, as the media get's
/// backstop is; the three growing loops charge it as they build
/// ([`charge_body`]) and this stays as the backstop for every other body.
fn llsd_reply(name: &str, body: String) -> CapAnswer {
    let bytes = body.into_bytes();
    if bytes.len() > MAX_LLSD {
        return reply_bound_refusal(name, bytes.len());
    }
    CapAnswer {
        handled: true,
        status: StatusCode::OK,
        content_type: CONTENT_TYPE.to_owned(),
        body: bytes,
        content_range: None,
    }
}

/// A connector the region never opened. The pin registers no cap without an
/// `IExperienceService` (`RegionLoaded` 98–103 returns), so a request to one of
/// these names reaches no handler and answers the 404; Ferroan granted the name
/// on `Enabled` alone, so the handler answers that same 404.
fn service_error(error: &ExperienceClientError) -> CapAnswer {
    match error {
        ExperienceClientError::Disabled => CapAnswer::miss(),
        _ => server_error(),
    }
}

/// A read the pin's service threw on, reaching the handler uncaught. The pin's
/// HTTP layer answers a handler throw with its 500; Ferroan answers the same and
/// writes no body, as the pin's error page is not a caps reply.
fn server_error() -> CapAnswer {
    CapAnswer {
        handled: true,
        status: StatusCode::INTERNAL_SERVER_ERROR,
        content_type: CONTENT_TYPE.to_owned(),
        body: Vec::new(),
        content_range: None,
    }
}

/// The 405 `HandleExperiencePreferences`' dispatch default sets (182–186):
/// the status and nothing else, so the body is empty and the wire carries the
/// layer's default content type, as every other answer here does.
fn method_not_allowed() -> CapAnswer {
    CapAnswer {
        handled: true,
        status: StatusCode::METHOD_NOT_ALLOWED,
        content_type: CONTENT_TYPE.to_owned(),
        body: Vec::new(),
        content_range: None,
    }
}

/// A request the reply bound or the query bound refuses. The pin caps neither,
/// so this is Ferroan's refusal; the body is empty and the status 400, as the
/// media and inventory bounds answer their own refusals.
fn bad_request() -> CapAnswer {
    CapAnswer {
        handled: true,
        status: StatusCode::BAD_REQUEST,
        content_type: CONTENT_TYPE.to_owned(),
        body: Vec::new(),
        content_range: None,
    }
}

/// The answer [`ExperienceCaps::reserve_revoke`] leaves when the bound is full
/// (Q721's review FIX A): the status and nothing else, as every other answer here
/// does, and Ferroan's own — the pin's queue is unbounded, so no PUT of this cap
/// ever meets a bound at the pin and there is no pin answer to match.
///
/// 503 and not the 400 [`bad_request`] gives the reply and query bounds: those
/// refuse a request whose *shape* the bound will not carry, and this body's shape
/// is fine. What is refused here is a region at its bound, which is what 503 says
/// and what the viewer's own retry then meets — the frame will have drained by
/// then, or the refusal is still true and the block is still not stored.
fn service_unavailable() -> CapAnswer {
    CapAnswer {
        handled: true,
        status: StatusCode::SERVICE_UNAVAILABLE,
        content_type: CONTENT_TYPE.to_owned(),
        body: Vec::new(),
        content_range: None,
    }
}

/// `HttpUtility.ParseQueryString` over one cap's query, as
/// `OSHttpServer/HttpRequest.cs` 158 parses `m_uri.Query` and
/// `OSHttpRequest.BuildQueryHashtable` 278–293 turns it into `Query`. Terms
/// split on `&`; each splits on its first `=`, a term with none becoming a null
/// key (recorded here as the empty key) carrying the whole term as its value;
/// both halves are `HttpUtility.UrlDecode`d, `+` a space and `%HH` a UTF-8 byte.
/// Repeated keys keep every value in order, `get` answering the comma-joined
/// values as `NameValueCollection.Get` does and `get_values` the array
/// `GetValues` does. The empty key is kept for the parser's own completeness;
/// the hashtable reads below never see it, as `BuildQueryHashtable` sends every
/// empty or null key to `QueryFlags`.
struct Query(Vec<(String, String)>);

impl Query {
    /// `NameValueCollection.Get(name)`: the values for `name` joined by `,`,
    /// or `None` when the key is absent.
    fn get(&self, name: &str) -> Option<String> {
        let mut values = self.0.iter().filter(|(key, _)| key == name);
        let first = values.next()?;
        let mut joined = first.1.clone();
        for (_, value) in values {
            joined.push(',');
            joined.push_str(value);
        }
        Some(joined)
    }

    /// `NameValueCollection.GetValues(name)`: every value for `name`, in order.
    fn get_values(&self, name: &str) -> Vec<&str> {
        self.0
            .iter()
            .filter(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
            .collect()
    }
}

/// Parse one cap's query string, bounded as `ferroan_http` bounds a service
/// query. An `Err` is the refusal the bound answers.
fn parse_query(query: &str) -> Result<Query, CapAnswer> {
    if query.len() > MAX_QUERY_BYTES {
        ferroan_diag::refuse(
            HTTP_QUERY_BYTES,
            Kind::Hard,
            MAX_QUERY_BYTES as u64,
            query.len() as u64,
            "experience caps query",
        );
        return Err(bad_request());
    }
    let mut pairs = Vec::new();
    if !query.is_empty() {
        for term in query.split('&') {
            if term.is_empty() {
                continue;
            }
            if pairs.len() >= MAX_QUERY_FIELDS {
                ferroan_diag::refuse(
                    HTTP_FIELDS,
                    Kind::Hard,
                    MAX_QUERY_FIELDS as u64,
                    (pairs.len() + 1) as u64,
                    "experience caps query",
                );
                return Err(bad_request());
            }
            let (raw_key, raw_value) = match term.split_once('=') {
                Some((key, value)) => (key, value),
                // A term with no `=` is a null key carrying the term; the empty
                // key stands in for it, and `BuildQueryHashtable` sends it to
                // `QueryFlags` either way.
                None => ("", term),
            };
            pairs.push((
                ferroan_http::url_decode(raw_key),
                ferroan_http::url_decode(raw_value),
            ));
        }
    }
    Ok(Query(pairs))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> ExperienceInfo {
        ExperienceInfo {
            public_id: Uuid::from_u128(0x1000),
            owner_id: Uuid::from_u128(0x2000),
            group_id: Uuid::from_u128(0x3000),
            name: "Test".into(),
            description: "desc".into(),
            logo: Uuid::from_u128(0x4000),
            marketplace: String::new(),
            slurl: "slurl".into(),
            properties: 7,
            maturity: 2,
        }
    }

    /// `Initialise` 47–61: the `[Experience]` section's `Enabled` read with
    /// `GetString` and compared to the string `true`. Nini strips a value's
    /// surrounding quotes but keeps the whitespace inside them, so a padded
    /// `" true "` reads off; the compare is case-sensitive, so `True`, `TRUE`,
    /// `1` and an absent key all read off.
    #[test]
    fn the_gate_is_the_string_compare_initialise_reads() {
        for (text, want) in [
            ("[Experience]\nEnabled = true\n", true),
            ("[Experience]\nEnabled = \"true\"\n", true),
            ("[Experience]\nEnabled = \" true \"\n", false),
            ("[Experience]\nEnabled = True\n", false),
            ("[Experience]\nEnabled = TRUE\n", false),
            ("[Experience]\nEnabled = 1\n", false),
            ("[Experience]\nEnabled = false\n", false),
            ("[Experience]\n", false),
            ("[Startup]\n", false),
        ] {
            assert_eq!(enabled(&Config::parse(text).unwrap()), want, "{text:?}");
        }
    }

    /// `RegisterCaps` 131–165: the ten read names and — since Q644, which
    /// ports the cap's GET — `ExperiencePreferences` (161–165), and only
    /// those, when the module is on. The three remaining write names are
    /// Q669's.
    #[test]
    fn the_grant_registers_the_fourteen_names_in_the_registration_order() {
        let mut off = CapGrantSet::default();
        grant(&mut off, &Config::parse("[Startup]\n").unwrap());
        assert!(
            off.iter().next().is_none(),
            "off granted {:?}",
            off.iter().map(|(name, _)| name).collect::<Vec<_>>()
        );

        let mut on = CapGrantSet::default();
        grant(
            &mut on,
            &Config::parse("[Experience]\nEnabled = true\n").unwrap(),
        );
        for name in REGISTERED_CAPS {
            assert!(on.contains(name), "on did not grant {name}");
        }
        // `RegisterCaps` 131–165 registers the fourteen in this order, and the
        // grant keeps it: the capture's gate rows read the same fourteen back
        // off the `Caps` the pin's own event produced, in the same order, and
        // `the_capture_gate_rows_agree_with_the_grant_except_where_deviation_one_says`
        // compares the two name by name.
        let granted: Vec<&str> = on.iter().map(|(name, _)| name).collect();
        assert_eq!(
            granted, REGISTERED_CAPS,
            "the grant is not the fourteen names in registration order"
        );
        assert_eq!(
            granted.len(),
            14,
            "the grant is not fourteen names but {}",
            granted.len()
        );
    }

    /// The nine gate rows of the capture, replayed through this module's own
    /// gate and grant. Each row's config is rebuilt from what the oracle wrote
    /// into Nini — the section's presence, and the `Enabled` value quoted so a
    /// padded ` true ` reaches the parser padded and not trimmed — and the
    /// verdict is compared with the row's `module_enabled`.
    ///
    /// The two grants are then set beside each other, name by name and in
    /// order. The pin registers the fourteen names only where the scene also
    /// holds an `IExperienceService`, because `RegionLoaded` 98–105 returns
    /// before it subscribes `OnRegisterCaps` without one, and this side grants
    /// the same fourteen — Q643's ten read names, Q644's `ExperiencePreferences`
    /// and Q669's other three — on `Enabled` alone. So the two part on exactly
    /// the rows the gate turned on — the pin's count being fourteen with a
    /// service and none without, which is deviation 1 in
    /// `docs/found/Q643.md` — and on no row the gate left off.
    #[test]
    fn the_capture_gate_rows_agree_with_the_grant_except_where_deviation_one_says() {
        let fixture = caps_fixture();
        let gate = fixture["gate"].as_array().expect("the gate rows");
        assert!(!gate.is_empty(), "the capture recorded no gate row");
        let mut measured = 0;
        for row in gate {
            let label = row["label"]
                .as_str()
                .unwrap_or_else(|| panic!("a gate row without a label"));
            let mut text = String::from("[Startup]\n");
            if row["section"].as_bool().expect("a section flag") {
                text.push_str(&format!("[{SECTION}]\n"));
                if let Some(value) = row["enabled"].as_str() {
                    text.push_str(&format!("{ENABLED_KEY} = \"{value}\"\n"));
                }
            }
            let config = Config::parse(&text).unwrap();
            let on = enabled(&config);
            assert_eq!(
                on,
                row["module_enabled"].as_bool().expect("a module_enabled"),
                "{label}: the gate answered differently from the pin's"
            );

            let mut granted = CapGrantSet::default();
            grant(&mut granted, &config);
            let names: Vec<&str> = granted.iter().map(|(name, _)| name).collect();
            if on {
                assert_eq!(
                    names, REGISTERED_CAPS,
                    "{label}: the grant is not the fourteen names in registration order"
                );
            } else {
                assert!(
                    names.is_empty(),
                    "{label}: the gate left the module off and {names:?} was granted"
                );
            }

            let caps = row["caps"].as_array().expect("the caps");
            assert_eq!(
                caps.len(),
                14,
                "{label}: the capture recorded {} names",
                caps.len()
            );
            let pin: Vec<&str> = caps
                .iter()
                .filter(|cap| cap["granted"].as_bool().unwrap_or(false))
                .map(|cap| cap["name"].as_str().expect("a cap name"))
                .collect();
            let service = row["service"].as_bool().expect("a service flag");
            if on {
                assert_eq!(
                    pin.len(),
                    if service { 14 } else { 0 },
                    "{label}: the pin registered {} of the fourteen",
                    pin.len()
                );
                if service {
                    assert_eq!(
                        pin, REGISTERED_CAPS,
                        "{label}: the pin's fourteen names are not the fourteen this side \
                         grants, in registration order"
                    );
                } else {
                    // Deviation 1's row: the pin registered nothing because the
                    // scene holds no service, and this side grants the fourteen.
                    measured += 1;
                }
            } else {
                assert!(
                    pin.is_empty(),
                    "{label}: the pin registered {pin:?} with the module off"
                );
            }
        }
        assert_eq!(
            measured, 1,
            "deviation 1 is measured by the one no-service row and not by {measured}"
        );
    }

    /// One `ExperienceInfo` the capture records as the stub service's data for
    /// a row. Read field by field rather than through a decoder: the capture is
    /// the pin's own service data and not a document this crate wrote, so there
    /// is no decoder of this crate's to hand it to.
    fn recorded_info(row: &Value) -> ExperienceInfo {
        let data = &row["service_data"]["infos"][0];
        let text = |name: &str| {
            data[name]
                .as_str()
                .unwrap_or_else(|| panic!("the capture's info carries no {name}"))
                .to_owned()
        };
        let uuid = |name: &str| {
            Uuid::parse_str(&text(name))
                .unwrap_or_else(|error| panic!("the capture's {name} is not a uuid: {error}"))
        };
        let number = |name: &str| {
            data[name]
                .as_i64()
                .unwrap_or_else(|| panic!("the capture's info carries no {name}"))
                as i32
        };
        ExperienceInfo {
            public_id: uuid("public_id"),
            owner_id: uuid("owner_id"),
            group_id: uuid("group_id"),
            name: text("name"),
            description: text("description"),
            logo: uuid("logo"),
            marketplace: text("marketplace"),
            slurl: text("slurl"),
            properties: number("properties"),
            maturity: number("maturity"),
        }
    }

    /// The map `GetExperienceInfoGetHandler` 1329–1341 and
    /// `FindExperienceByNameGetHandler` 823–835 format identically: the fixed
    /// quota 128 and expiration 600, the keys in the pin's order, and
    /// `extended_metadata` the `HtmlEncode` of the logo-and-marketplace
    /// document (1327), an empty marketplace writing `<string />`.
    ///
    /// Neither half of this comparison is the module's. The info is the
    /// capture's own `service_data.infos` entry for `info present`, and the
    /// expectation is the `<map>` the pin's handler wrote into that row's
    /// recorded body, read between the `<array>` it opens and closes. An
    /// expected text written out of `experience_map`'s own `format!` would only
    /// ever fail when production changed and would never say whether the
    /// transcription matches the pin; this narrows the replay test's whole-body
    /// comparison down to the one map and still reads the pin.
    #[test]
    fn the_experience_map_is_the_pinned_format() {
        let fixture = caps_fixture();
        let cases = fixture["cases"]
            .as_array()
            .expect("the capture holds no row array");
        let row = cases
            .iter()
            .find(|case| case["label"].as_str() == Some("info present"))
            .expect("the capture holds no `info present` row");
        let body = recorded_body(cases, "info present");
        let written = body
            .split("<key>experience_keys</key><array>")
            .nth(1)
            .and_then(|rest| rest.split("</array>").next())
            .expect("the row's body does not open the array the map sits in");
        assert_eq!(experience_map(&recorded_info(row)), written);
    }

    /// The pin formats `description`, `name` and `slurl` with `string.Format`
    /// and escapes none of them (835, 1341), so a `<` lands raw and breaks the
    /// document exactly as it does at the pin. A non-empty marketplace is
    /// wrapped in `<string>…</string>` before the whole document is encoded.
    #[test]
    fn description_name_and_slurl_go_in_raw_and_a_marketplace_is_wrapped() {
        let mut info = sample();
        info.description = "a<b & c".into();
        info.marketplace = "m<s>".into();
        let map = experience_map(&info);
        assert!(
            map.contains("<key>description</key><string>a<b & c</string>"),
            "{map}"
        );
        // The marketplace sits inside extended_meta, which is HtmlEncode'd, so
        // its `<` and `>` become `&lt;` and `&gt;` within the encoded string.
        assert!(
            map.contains("&lt;string&gt;m&lt;s&gt;&lt;/string&gt;"),
            "{map}"
        );
    }

    /// `HttpUtility.ParseQueryString` semantics the handlers rely on: a
    /// repeated key comma-joins under `Get`/`this[name]` (which is what
    /// `BuildQueryHashtable` stores) and stays an array under `GetValues`; a
    /// term with no `=` is a null key `BuildQueryHashtable` routes to
    /// `QueryFlags`, so no named read sees it.
    #[test]
    fn the_query_parser_joins_repeated_keys_and_reads_values() {
        let query = parse_query("public_id=aaa&public_id=bbb&single=x&empty=&flag")
            .ok()
            .expect("the query parses");
        assert_eq!(query.get("public_id").as_deref(), Some("aaa,bbb"));
        assert_eq!(query.get_values("public_id"), vec!["aaa", "bbb"]);
        assert_eq!(query.get("single").as_deref(), Some("x"));
        assert_eq!(query.get("empty").as_deref(), Some(""));
        assert_eq!(query.get("missing"), None);
        assert_eq!(query.get_values("missing"), Vec::<&str>::new());
        // `flag` carries no `=`, so its key is the empty one, not `flag`.
        assert_eq!(query.get("flag"), None);
    }

    #[test]
    fn the_query_parser_url_decodes_both_halves() {
        let query = parse_query("q=a%20b+c&n=%3Cx")
            .ok()
            .expect("the query parses");
        assert_eq!(query.get("q").as_deref(), Some("a b c"));
        assert_eq!(query.get("n").as_deref(), Some("<x"));
    }

    /// `List.Union`: distinct, the first sequence's order, then each element of
    /// the second not already present in the second's order. A duplicate inside
    /// the owned list keeps its first place and drops later copies.
    #[test]
    fn union_is_distinct_first_order_then_the_rest() {
        let id = Uuid::from_u128;
        assert_eq!(
            union(&[id(1), id(1), id(2)], &[id(2), id(3), id(1)]),
            vec![id(1), id(2), id(3)]
        );
        assert_eq!(union(&[], &[id(1)]), vec![id(1)]);
        assert_eq!(union(&[id(1)], &[]), vec![id(1)]);
    }

    /// `Uri.EscapeDataString`: the unreserved set passes through and every other
    /// UTF-8 byte becomes `%XX` in uppercase hex.
    #[test]
    fn escape_data_string_passes_the_unreserved_set_and_encodes_the_rest() {
        assert_eq!(escape_data_string("aZ09-_.~"), "aZ09-_.~");
        assert_eq!(escape_data_string(" "), "%20");
        assert_eq!(escape_data_string("a b&c=d"), "a%20b%26c%3Dd");
        assert_eq!(escape_data_string("<"), "%3C");
        assert_eq!(escape_data_string("é"), "%C3%A9");
    }

    /// The two directions a query value's padding turns on (802–803), against
    /// the parse this row now uses rather than a local one: .NET's integer
    /// parsers strip U+0009–U+000D and U+0020 and accept trailing NULs, while
    /// `str::trim()` takes the whole Unicode whitespace set and refuses a NUL.
    /// The capture's three padded `FindExperienceByName` rows are the handler's
    /// half of the same rule; this is the half that says which parse the row
    /// rests on, so a swap back to `trim()` reddens here as well.
    #[test]
    fn the_page_parse_strips_what_net_strips_and_nothing_else() {
        assert_eq!(parse_i32("3"), Some(3));
        assert_eq!(parse_i32(" 3 "), Some(3));
        assert_eq!(parse_i32("\t3\r\n"), Some(3));
        assert_eq!(parse_i32("+3"), Some(3));
        assert_eq!(parse_i32("-3"), Some(-3));
        assert_eq!(parse_i32("2147483647"), Some(i32::MAX));
        assert_eq!(parse_i32("-2147483648"), Some(i32::MIN));
        // The trailing NUL .NET takes, and the order it takes it in: a NUL
        // that is not last refuses, and so does a NUL in front of the digits.
        assert_eq!(parse_i32("3\0"), Some(3));
        assert_eq!(parse_i32("3 \0"), Some(3));
        assert_eq!(parse_i32("3\0 "), None);
        assert_eq!(parse_i32("\u{0}3"), None);
        // Whitespace outside the six, which `str::trim()` would strip.
        assert_eq!(parse_i32("3\u{0085}"), None);
        assert_eq!(parse_i32("\u{00a0}3"), None);
        assert_eq!(parse_i32("3.0"), None);
        assert_eq!(parse_i32("2abc"), None);
        assert_eq!(parse_i32(""), None);
        assert_eq!(parse_i32("2147483648"), None);
    }

    #[test]
    fn an_empty_list_is_undef_and_a_full_list_is_an_array() {
        assert_eq!(uuid_array_or_undef(&[]), "<undef />");
        let one = Uuid::from_u128(1);
        assert_eq!(
            uuid_array_or_undef(&[one]),
            format!("<array><uuid>{one}</uuid></array>")
        );
    }

    /// The two `IsExperience*` handlers' whole answer (1167, 1203).
    #[test]
    fn status_answer_is_the_pinned_boolean_document() {
        assert_eq!(
            status_answer(IS_EXPERIENCE_ADMIN, true).body,
            b"<?xml version=\"1.0\" ?><llsd><map><key>status</key><boolean>true</boolean></map></llsd>"
                .to_vec()
        );
        assert_eq!(
            status_answer(IS_EXPERIENCE_CONTRIBUTOR, false).body,
            b"<?xml version=\"1.0\" ?><llsd><map><key>status</key><boolean>false</boolean></map></llsd>"
                .to_vec()
        );
    }

    /// `PageUrl` 856–860 builds the raw re-query URL and `HtmlEncode` wraps it
    /// (846, 849), so the `&` separators come out `&amp;` while the already
    /// percent-encoded query is left alone.
    #[test]
    fn the_page_url_carries_the_escaped_query_html_encoded() {
        let url = page_url_key("/caps/x", "a b", "next_page_url", 2, 30);
        assert!(url.starts_with("<key>next_page_url</key><string>"), "{url}");
        assert!(
            url.contains("page=2&amp;page_size=30&amp;query=a%20b"),
            "{url}"
        );
        assert!(url.ends_with("</string>"), "{url}");
    }

    /// The query bounds. The pin's `ParseQueryString` caps nothing, so a longer
    /// query or a longer term list is refused here under the http ids.
    #[test]
    fn a_query_past_the_byte_or_field_bound_is_refused() {
        let at_bytes = "q=".len() + (MAX_QUERY_BYTES - 2);
        assert_eq!(at_bytes, MAX_QUERY_BYTES);
        assert!(parse_query(&"q".repeat(MAX_QUERY_BYTES + 1)).is_err());
        assert!(parse_query(&format!("q={}", "x".repeat(MAX_QUERY_BYTES - 2))).is_ok());
        let many = vec!["a=1"; MAX_QUERY_FIELDS + 1].join("&");
        assert!(parse_query(&many).is_err());
        let few = vec!["a=1"; MAX_QUERY_FIELDS].join("&");
        assert!(parse_query(&few).is_ok());
    }

    /// The reply bound. A body past the cap is refused with the pin's bad
    /// request and an empty body; one at the cap is answered as built.
    #[test]
    fn a_reply_past_the_cap_is_refused_with_a_bad_request() {
        let over = llsd_reply(GET_EXPERIENCES, "x".repeat(MAX_LLSD + 1));
        assert!(over.handled);
        assert_eq!(over.status, StatusCode::BAD_REQUEST);
        assert!(over.body.is_empty());
        let at = llsd_reply(GET_EXPERIENCES, "x".repeat(MAX_LLSD));
        assert_eq!(at.status, StatusCode::OK);
        assert_eq!(at.body.len(), MAX_LLSD);
    }

    /// The charge the growing loops make, at its boundary: a body at the bound
    /// keeps going and one byte past it answers the refusal the final check
    /// answers — the same bad request, the same empty body, and the same id
    /// reported (`reply_bound_refusal` is the one path both take, so a
    /// comparison moved in either moves this test and the two refusals cannot
    /// drift apart).
    #[test]
    fn the_charge_refuses_one_byte_past_the_bound_and_no_earlier() {
        assert!(
            charge_body(&"x".repeat(MAX_LLSD), GET_EXPERIENCE_INFO).is_none(),
            "a body at the bound is the body the final check answers as built"
        );
        let answer = charge_body(&"x".repeat(MAX_LLSD + 1), GET_EXPERIENCE_INFO)
            .expect("a body one byte past the bound refuses");
        assert!(answer.handled);
        assert_eq!(answer.status, StatusCode::BAD_REQUEST);
        assert!(answer.body.is_empty());
    }

    /// The three request-body bounds the write half charges, at the values
    /// [docs/limits](../../../docs/limits) publishes and not at the constants
    /// they are named from: `region.experience-preferences-body`'s 64 KiB,
    /// `region.experience-update-body`'s 1 MiB and
    /// `region.experience-metadata-body`'s 16 KiB. A bound moved in either
    /// direction moves this test, which is the point — a constant raised beside
    /// its document leaves the document false, and the document is what an
    /// operator reads.
    ///
    /// One byte past a bound answers the refusal, the bad request with an empty
    /// body; one byte at it reaches the parse, which for these bodies answers
    /// the pin's 500 and not the bound's 400, so the two refusals cannot be
    /// mistaken for one another and the boundary is measured on both sides. The
    /// connector is opened because each handler gates on it before the charge,
    /// and the URI is never reached: a refusal answers before any service call.
    #[tokio::test]
    async fn each_write_body_bound_refuses_one_byte_past_its_documented_value() {
        let config = Config::parse(
            "[Modules]\nExperienceServices = RemoteExperienceServicesConnector\n\
             [ExperienceService]\nExperienceServerURI = http://127.0.0.1:1\n",
        )
        .expect("the config parses");
        let client = ExperienceClient::open(&config)
            .await
            .expect("the remote connector opens");
        assert!(client.enabled(), "the charge sits behind the enabled gate");
        let caps = Arc::new(ExperienceCaps::new(client, GroupsClient::default()));

        for (name, method, documented) in [
            (EXPERIENCE_PREFERENCES, "PUT", 64 * 1024),
            (UPDATE_EXPERIENCE, "POST", 1024 * 1024),
            (GET_METADATA, "POST", 16 * 1024),
        ] {
            for (past, refuses) in [(1, true), (0, false)] {
                let answer = (caps.service())(CapExchange {
                    name: name.to_owned(),
                    path: format!("/caps/{name}"),
                    method: method.to_owned(),
                    query: String::new(),
                    range: None,
                    body: vec![b'x'; documented + past],
                    agent_id: Uuid::nil(),
                    peer: None,
                })
                .await;
                let side = if refuses { "past" } else { "at" };
                assert!(
                    answer.handled,
                    "{name} {side} its documented bound: the cap did not answer"
                );
                if refuses {
                    assert_eq!(
                        answer.status,
                        StatusCode::BAD_REQUEST,
                        "{name} {side} its documented bound answers the refusal"
                    );
                    assert!(
                        answer.body.is_empty(),
                        "{name} {side} its documented bound: a refusal carries no body"
                    );
                } else {
                    assert_ne!(
                        answer.status,
                        StatusCode::BAD_REQUEST,
                        "{name} {side} its documented bound is parsed, not refused"
                    );
                }
            }
        }
    }

    /// Deviation 1's gate on the four write names, which
    /// `the_preferences_cap_misses_when_the_connector_is_off` carries for
    /// `ExperiencePreferences` alone: a region that never opened the connector
    /// registered no path, and each of the four misses like any other
    /// unregistered one. The gate runs before the bound is charged, so the two
    /// over-bound bodies below answer the 404 and not the 400 — which is the
    /// order the pin's own registration has, `RegionLoaded` 98–105 returning
    /// before it subscribes `OnRegisterCaps`.
    ///
    /// `GetMetadataPostHandler` reads no service and only the scene, and its
    /// gate is still the pin's: the pin registers the name at all only with a
    /// connector, so answering it the scene's over an off one would be an answer
    /// the pin never gives.
    #[tokio::test]
    async fn the_four_write_names_miss_when_the_connector_is_off() {
        let config = Config::parse("[Modules]\n").unwrap();
        let client = ExperienceClient::open(&config).await.unwrap();
        assert!(!client.enabled());
        let groups = GroupsClient::from_config(&config).unwrap();
        let caps = Arc::new(ExperienceCaps::new(client, groups));

        let over_update = "x".repeat(MAX_UPDATE_BODY + 1);
        let over_metadata = "x".repeat(MAX_METADATA_BODY + 1);
        for (name, method, body) in [
            (AGENT_EXPERIENCES, "GET", String::new()),
            (AGENT_EXPERIENCES, "POST", String::new()),
            (
                EXPERIENCE_PREFERENCES,
                "PUT",
                "<llsd><map></map></llsd>".to_owned(),
            ),
            (EXPERIENCE_PREFERENCES, "DELETE", String::new()),
            (UPDATE_EXPERIENCE, "POST", over_update),
            (GET_METADATA, "POST", over_metadata),
        ] {
            let answer = (caps.service())(CapExchange {
                name: name.to_owned(),
                path: format!("/caps/{name}"),
                method: method.to_owned(),
                query: String::new(),
                range: None,
                body: body.as_bytes().to_vec(),
                agent_id: Uuid::nil(),
                peer: None,
            })
            .await;
            assert!(
                !answer.handled,
                "{name} {method}: the unregistered name misses"
            );
            assert_eq!(
                answer.status.as_u16(),
                404,
                "{name} {method}: the unregistered name misses"
            );
        }
    }

    /// The real path, end to end: `ExperienceCaps::new` over the off connector
    /// and the shipped default groups client, driven through `service` with a
    /// `CapExchange` — the same closure `main.rs::serve` puts in the region's
    /// caps chain, so these tests cross the dispatch, the method rule and the
    /// name table and not only the body builders.
    ///
    /// The expectations are the pin's own literals, transcribed from the
    /// handler lines each doc comment cites. They are transcriptions and not
    /// captures: the byte comparison against a recording of the pinned
    /// handlers is outstanding, and nothing here stands in for it.
    fn off_caps() -> Arc<ExperienceCaps> {
        Arc::new(ExperienceCaps::new(
            ExperienceClient::off(),
            GroupsClient::default(),
        ))
    }

    fn exchange(name: &str, method: &str, query: &str) -> CapExchange {
        CapExchange {
            name: name.to_owned(),
            path: format!("/caps/{name}"),
            method: method.to_owned(),
            query: query.to_owned(),
            range: None,
            body: Vec::new(),
            agent_id: Uuid::nil(),
            peer: None,
        }
    }

    async fn ask(caps: &Arc<ExperienceCaps>, name: &str, method: &str, query: &str) -> CapAnswer {
        (caps.service())(exchange(name, method, query)).await
    }

    fn body_of(answer: &CapAnswer) -> String {
        String::from_utf8(answer.body.clone()).expect("a reply a cap wrote is UTF-8")
    }

    /// `RegionExperiencesGetHandler` 1228–1283 and `GroupExperiencesGetHandler`
    /// 928–947: the two caps that read no service and no estate store answer
    /// their whole body with the connector off — every estate list `<undef />`
    /// and `default` the empty uuid, which is what the pin writes for an estate
    /// that stores none, and the group cap the always-empty array whatever the
    /// query carries, because the group id is read from a `Query` key
    /// `BuildQueryHashtable` never populates (TB392).
    #[tokio::test]
    async fn the_two_caps_that_read_no_service_answer_their_whole_body() {
        let caps = off_caps();

        let region = ask(&caps, REGION_EXPERIENCES, "GET", "").await;
        assert!(region.handled);
        assert_eq!(region.status, StatusCode::OK);
        assert_eq!(
            body_of(&region),
            concat!(
                "<llsd><map><key>allowed</key><undef />",
                "<key>blocked</key><undef />",
                "<key>default</key><uuid /><key>disabled</key><undef />",
                "<key>trusted</key><undef />",
                "</map></llsd>",
            )
        );

        for query in [
            "",
            "group_id=00000000-0000-0000-0000-0000000000b1",
            "00000000-0000-0000-0000-0000000000b1",
            "=00000000-0000-0000-0000-0000000000b1",
        ] {
            let group = ask(&caps, GROUP_EXPERIENCES, "GET", query).await;
            assert!(group.handled, "{query:?}");
            assert_eq!(group.status, StatusCode::OK, "{query:?}");
            assert_eq!(
                body_of(&group),
                "<llsd><map><key>experience_ids</key><array></array></map></llsd>",
                "{query:?}"
            );
        }
    }

    /// `ExperienceQueryGetHandler` 890–906, the behaviour the row names: every
    /// id that parses answers `true` and nothing else does, so the viewer
    /// clears nothing. The csv is split on `,`, each part trimmed with
    /// `String.Trim`, and read with `UUID.TryParse`; a part that does not parse
    /// contributes no key and the rest still do. An absent or empty `experiences`
    /// writes the empty inner map, which is the same document the pin writes.
    #[tokio::test]
    async fn experience_query_answers_true_for_every_id_that_parses() {
        let caps = off_caps();
        let one = Uuid::from_u128(0x1000);
        let two = Uuid::from_u128(0x2000);
        let head = "<?xml version=\"1.0\" ?><llsd><map><key>experiences</key><map>";
        let tail = "</map></map></llsd>";
        let entry = |id: Uuid| format!("<key>{id}</key><boolean>true</boolean>");

        let cases = [
            ("", format!("{head}{tail}")),
            ("experiences=", format!("{head}{tail}")),
            ("experiences=not-a-uuid", format!("{head}{tail}")),
            (
                &format!("experiences={one}"),
                format!("{head}{}{tail}", entry(one)),
            ),
            (
                &format!("experiences={one},{two}"),
                format!("{head}{}{}{tail}", entry(one), entry(two)),
            ),
            // The pin trims with `String.Trim`, so the spaces around the second
            // id do not stop it parsing.
            (
                &format!("experiences={one},%20{two}"),
                format!("{head}{}{}{tail}", entry(one), entry(two)),
            ),
            // A malformed part contributes no key; the parts either side do.
            (
                &format!("experiences={one},not-a-uuid,{two}"),
                format!("{head}{}{}{tail}", entry(one), entry(two)),
            ),
        ];
        for (query, expected) in cases {
            let answer = ask(&caps, EXPERIENCE_QUERY, "GET", query).await;
            assert!(answer.handled, "{query:?}");
            assert_eq!(answer.status, StatusCode::OK, "{query:?}");
            assert_eq!(body_of(&answer), expected, "{query:?}");
        }
    }

    /// The seven caps that read the connector answer the 404 a request to an
    /// unregistered cap path takes when the connector is off: `service_error`
    /// maps `ExperienceClientError::Disabled` to `CapAnswer::miss`, with no
    /// body and the listener's own content type. At the pin the module
    /// registers nothing at all without a connector (`RegionLoaded` 98–103
    /// returns), so the viewer's request to the path finds no handler and the
    /// listener answers 404 there too; the two agree. The three caps that do
    /// not agree are the two above and `ExperienceQuery`, and deviation 1 in
    /// `docs/found/Q643.md` records the difference.
    #[tokio::test]
    async fn the_seven_caps_that_read_the_connector_answer_404_when_it_is_off() {
        let caps = off_caps();
        let id = "00000000-0000-0000-0000-000000001000";
        let cases = [
            (GET_EXPERIENCES, ""),
            (GET_ADMIN_EXPERIENCES, ""),
            (GET_CREATOR_EXPERIENCES, ""),
            (GET_EXPERIENCE_INFO, &format!("public_id={id}")),
            (IS_EXPERIENCE_ADMIN, &format!("experience_id={id}")),
            (IS_EXPERIENCE_CONTRIBUTOR, &format!("experience_id={id}")),
            (FIND_EXPERIENCE_BY_NAME, "query=alpha"),
        ];
        for (name, query) in cases {
            let answer = ask(&caps, name, "GET", query).await;
            assert!(!answer.handled, "{name} {query:?}");
            assert_eq!(answer.status, StatusCode::NOT_FOUND, "{name} {query:?}");
            assert!(answer.body.is_empty(), "{name} {query:?}");
        }
    }

    /// The pin registers the ten read names for GET only: each read handler's
    /// second constructor passes `"GET"` to `BaseStreamHandler` — the ten
    /// `base("GET", path, null, null)` lines at 784, 882, 922, 1148, 1184, 1222,
    /// 1298, 1364, 1411 and 1461 — so a request of any other method finds no
    /// handler on the path, and a name the grant does not carry is not registered
    /// at all. Both take the same miss, which [`handle`](Self::handle) answers
    /// before it dispatches on the name.
    #[tokio::test]
    async fn a_method_that_is_not_get_on_a_read_name_misses() {
        let caps = off_caps();
        for name in [
            GET_EXPERIENCES,
            GET_ADMIN_EXPERIENCES,
            GET_CREATOR_EXPERIENCES,
            GET_EXPERIENCE_INFO,
            IS_EXPERIENCE_ADMIN,
            IS_EXPERIENCE_CONTRIBUTOR,
            REGION_EXPERIENCES,
            GROUP_EXPERIENCES,
            FIND_EXPERIENCE_BY_NAME,
            EXPERIENCE_QUERY,
            "NotACap",
        ] {
            for method in ["POST", "PUT", "DELETE", "HEAD", "PATCH", ""] {
                let answer = ask(&caps, name, method, "experiences=").await;
                assert!(!answer.handled, "{name} {method}");
                assert_eq!(answer.status, StatusCode::NOT_FOUND, "{name} {method}");
                assert!(answer.body.is_empty(), "{name} {method}");
            }
        }
    }

    /// `UpdateExperience` (150) and `GetMetadata` (151) are the two names
    /// registered as `base("POST", path)` — 965 and 1035 — so the method rule is
    /// the other way round: POST is the handler and every other method is the
    /// miss. The pin's routing is method-keyed — `GetHandlerKey(request.HttpMethod,
    /// path)` at `BaseHttpServer.cs` 721 looks the handler up under the request's
    /// own method — so a non-POST request misses there whatever the connector
    /// holds, and the miss is the 404 no handler wrote.
    ///
    /// The off-connector half carries deviation 1 in [docs/found/Q643.md]: the
    /// gate answers the miss before any body, so that half alone cannot tell the
    /// method rule from the gate — both answer the identical miss. The
    /// open-connector half is what proves the rule. The gate is passed there, and
    /// a non-POST request that reached the handler would answer the 500 an empty
    /// body's parse throw gives (`ReadFully` 974 and 1043, the throw at 978 and
    /// 1045, `BaseHttpServer.HandleRequest`'s catch 870–880), so deleting the
    /// method guard in `handle` turns every non-POST row below red. The POST
    /// cases show the handler running where the miss stopped: the empty body's
    /// 500 for both names — an empty body fails every sniff in `parse_body` and
    /// answers no `Map` from `from_xml` — and, for `GetMetadata`, the real
    /// document a parsable body answers with the scene read unbound, the pin's
    /// own absent-part undef (1017), on the capture's body shape with the
    /// replay's placed ids. The connector's URI is never reached: no case below
    /// calls the service, the same dead URI the bound test above uses for the
    /// same reason.
    #[tokio::test]
    async fn the_two_post_handlers_miss_on_every_method_but_post() {
        let caps = off_caps();
        for name in [UPDATE_EXPERIENCE, GET_METADATA] {
            for method in ["GET", "PUT", "DELETE", "HEAD", "PATCH", ""] {
                let answer = ask(&caps, name, method, "experiences=").await;
                assert!(!answer.handled, "{name} {method}");
                assert_eq!(answer.status, StatusCode::NOT_FOUND, "{name} {method}");
                assert!(answer.body.is_empty(), "{name} {method}");
            }
        }

        let config = Config::parse(
            "[Modules]\nExperienceServices = RemoteExperienceServicesConnector\n\
             [ExperienceService]\nExperienceServerURI = http://127.0.0.1:1\n",
        )
        .expect("the config parses");
        let client = ExperienceClient::open(&config)
            .await
            .expect("the remote connector opens");
        assert!(
            client.enabled(),
            "the open half sits behind the enabled gate"
        );
        let caps = Arc::new(ExperienceCaps::new(client, GroupsClient::default()));

        for name in [UPDATE_EXPERIENCE, GET_METADATA] {
            for method in ["GET", "PUT", "DELETE", "HEAD", "PATCH", ""] {
                let answer = ask(&caps, name, method, "").await;
                assert!(
                    !answer.handled,
                    "{name} {method}: the gate is passed, so only the method rule can miss"
                );
                assert_eq!(answer.status, StatusCode::NOT_FOUND, "{name} {method}");
                assert!(answer.body.is_empty(), "{name} {method}");
            }
            let answer = ask(&caps, name, "POST", "").await;
            assert!(
                answer.handled,
                "{name} POST: the handler answers where a non-POST misses"
            );
            assert_eq!(
                answer.status,
                StatusCode::INTERNAL_SERVER_ERROR,
                "{name} POST: the empty body's parse throw is the pin's 500"
            );
            assert!(
                answer.body.is_empty(),
                "{name} POST: the 500 carries no body"
            );
        }

        let body = format!(
            concat!(
                "<llsd><map><key>object-id</key><uuid>",
                "{object}",
                "</uuid><key>item-id</key><uuid>",
                "{item}",
                "</uuid></map></llsd>"
            ),
            object = WRITE_REPLAY_OBJECT,
            item = WRITE_REPLAY_ITEM,
        );
        let answer = (caps.service())(CapExchange {
            name: GET_METADATA.to_owned(),
            path: format!("/caps/{GET_METADATA}"),
            method: "POST".to_owned(),
            query: String::new(),
            range: None,
            body: body.as_bytes().to_vec(),
            agent_id: Uuid::nil(),
            peer: None,
        })
        .await;
        assert!(
            answer.handled,
            "GetMetadata POST: a parsable body is answered, not missed"
        );
        assert_eq!(answer.status, StatusCode::OK);
        // The literal the capture's undef steps carry in their `body` and the
        // pin writes at 1017 — and not [`metadata_undef`], the helper the
        // handler under test builds its own answer from: a comparison against
        // that helper stays green when the helper moves, as a mutation writing
        // the helper the empty map proved while this literal reddens.
        assert_eq!(body_of(&answer), "<llsd><undef/></llsd>");
    }

    // ---- the capture ----

    use serde_json::Value;
    use sha2::Digest as _;
    use std::collections::HashMap;

    /// `fixtures/experience/caps.json`: the ten read handlers' recorded bytes
    /// and the service replies they were answered from, written by
    /// `cargo xtask experience caps-generate` from
    /// `tools/experience-caps-oracle`. Both halves come out of the pin. The
    /// bytes are what the pin's own handler classes returned running the pin's
    /// own module over a stub service holding the row's data; the replies are
    /// the bytes the pin's own served post handler answered the form the pin's
    /// own connector posted for the same data. Nothing here is re-encoded by
    /// this crate.
    fn caps_fixture() -> Value {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/experience/caps.json"
        );
        let fixture: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        assert_eq!(
            fixture["pin"],
            ferroan_http::REFERENCE_TRANQUILLITY_REVISION
        );
        assert_eq!(fixture["backend"], serde_json::json!("in-process"));
        fixture
    }

    /// The two power bits and the content type the capture read out of the
    /// pin's assemblies, against the three this module carries: a pin that
    /// moved a bit or the layer's default content type moves the capture, and
    /// this is the test that says the module moved with it.
    #[test]
    fn the_capture_reads_the_bits_and_the_content_type_the_module_carries() {
        let powers = &caps_fixture()["powers"];
        assert_eq!(powers["experience_admin"].as_u64(), Some(EXPERIENCE_ADMIN));
        assert_eq!(
            powers["experience_creator"].as_u64(),
            Some(EXPERIENCE_CREATOR)
        );
        assert_eq!(powers["default_content_type"].as_str(), Some(CONTENT_TYPE));
    }

    fn hex(text: &str) -> Vec<u8> {
        let text = text.as_bytes();
        assert_eq!(text.len() % 2, 0, "an odd hex length");
        (0..text.len() / 2)
            .map(|i| {
                let digit = |byte: u8| match byte {
                    b'0'..=b'9' => byte - b'0',
                    b'a'..=b'f' => byte - b'a' + 10,
                    b'A'..=b'F' => byte - b'A' + 10,
                    other => panic!("not a hex digit: {}", other as char),
                };
                (digit(text[2 * i]) << 4) | digit(text[2 * i + 1])
            })
            .collect()
    }

    /// The groups body one case is answered with: the membership rows the
    /// capture's `group_powers` names, in the shape Q33d recorded from the pin
    /// at `fixtures/group-memberships/member.xml`. The powers themselves are
    /// this row's case data; the body's shape is that recording's, and
    /// [`GroupsClient::memberships`] reading it back is asserted per case.
    fn groups_document(powers: &serde_json::Map<String, Value>) -> Vec<u8> {
        let mut rows = String::new();
        for (index, (group, value)) in powers.iter().enumerate() {
            rows.push_str(&format!(
                "<m-{index} type=\"List\"><GroupID>{group}</GroupID>\
                 <GroupPowers>{}</GroupPowers></m-{index}>",
                value.as_u64().expect("a power mask")
            ));
        }
        format!(
            "<?xml version=\"1.0\"?><ServerResponse><RESULT type=\"List\">{rows}</RESULT></ServerResponse>"
        )
        .into_bytes()
    }

    /// What a row on [`NOT_REPRODUCED`] answers and posts instead of its own
    /// recorded bytes and forms.
    enum StandsIn {
        /// The bytes the capture records for another row, with the forms the
        /// capture recorded for this one: the deviation is in the answer and
        /// not in the calls, so what is compared is still the pin's own output.
        Captured(&'static str),
        /// What this module answers and posts, written out because the capture
        /// records the pin's answer for these rows and not this one's: the row
        /// measures a piece of the pin this crate does not carry, and the
        /// literals are what make the difference fail rather than pass silently
        /// if this module's own behaviour moves under it. They are regression
        /// guards on this module and not conformance proofs — no captured row
        /// states what this module owes until the row that owns the missing
        /// piece lands, and deriving them from a captured row that happens to
        /// carry the same bytes would claim an equivalence the fixture does not
        /// establish. Two of the three do coincide that way:
        /// `admin powers without presence` with `admin owned only`, and
        /// `is-admin powers without presence` with `is-admin power holder`.
        Written {
            body: &'static str,
            forms: &'static [&'static str],
        },
    }

    /// The recorded rows this module does not answer with the pin's own bytes,
    /// each with the deviation that says why and what it answers instead. None
    /// is dropped. The first is a defect in the pin, and [AGENTS.md]
    /// (../../../AGENTS.md) §1 keeps a bug's observable behaviour only where
    /// something depends on it. The other three are deviations 3 and 8 in
    /// `docs/found/Q643.md`: pieces of the pin — the estate lists, the
    /// presence the group powers belong to — that this crate does not carry
    /// yet, each naming the item that will. Deviation 2's row, `permissions
    /// agent never seen`, came off this table with Q644: the connect-time
    /// permission cache the pin answers it from is this module's now, and the
    /// replay fills it the way the login does, so the row is answered with the
    /// pin's own bytes.
    const NOT_REPRODUCED: &[(&str, &str, StandsIn)] = &[
        (
            "info no key",
            "deviation 9 in docs/found/Q643.md and TB393: `GetValues` answers null \
             for an absent key and the handler's `foreach` throws, so the pin \
             answers its layer's 500 where this answers the empty array an id it \
             cannot resolve gives",
            StandsIn::Captured("info missing id"),
        ),
        (
            "region estate set",
            "deviation 3 in docs/found/Q643.md: the three lists come from \
             `RegionInfo.EstateSettings`, which P5.16d (Q720) stores and P5.54 \
             (Q722) reads into the cap; until then this answers the empty estate, \
             the shape the pin writes for an estate that stores none",
            StandsIn::Captured("region estate empty"),
        ),
        (
            "admin powers without presence",
            "deviation 8 in docs/found/Q643.md: the pin gates the group read on a \
             scene presence (532–541) and answers the owned ids alone when the \
             agent has none; this holds no such cache and reads the groups \
             service, so the gate is always open and the group read is made",
            StandsIn::Written {
                body: "<llsd><map><key>experience_ids</key><array>\
                       <uuid>66666666-6666-4666-8666-666666666666</uuid>\
                       <uuid>77777777-7777-4777-8777-777777777777</uuid>\
                       </array></map></llsd>",
                forms: &[
                    "METHOD=getagentexperiences&AGENT=11111111-1111-4111-8111-111111111111",
                    "METHOD=getexperiencesforgroups&id_0=33333333-3333-4333-8333-333333333333",
                ],
            },
        ),
        (
            "is-admin powers without presence",
            "deviation 8 in docs/found/Q643.md, as above at 592–597: the pin \
             answers false for an agent it holds no presence for, and this reads \
             the groups service and answers the bit the agent's groups carry",
            StandsIn::Written {
                body: "<?xml version=\"1.0\" ?><llsd><map><key>status</key>\
                       <boolean>true</boolean></map></llsd>",
                forms: &["METHOD=getexperienceinfos&id_0=66666666-6666-4666-8666-666666666666"],
            },
        ),
    ];

    /// The body the capture records for one row, read by label.
    fn recorded_body<'a>(cases: &'a [Value], label: &str) -> &'a str {
        cases
            .iter()
            .find(|row| row["label"].as_str() == Some(label))
            .and_then(|row| row["body"].as_str())
            .unwrap_or_else(|| panic!("the capture holds no row {label} to read a body from"))
    }

    /// The two loopback services one case is answered by. `/experience` answers
    /// the recorded document for the exact form posted and keeps every form it
    /// received, so a case whose client posted a different form fails on the
    /// bytes of the form and not only on the reply; `/groups` answers the case's
    /// powers. A form nothing recorded answers 500 and is kept, so an unrecorded
    /// call is visible rather than silently served.
    struct CapsStub {
        replies: std::sync::Mutex<HashMap<String, Vec<u8>>>,
        forms: std::sync::Mutex<Vec<String>>,
        groups: std::sync::Mutex<Vec<u8>>,
        group_forms: std::sync::Mutex<Vec<String>>,
        /// The id a Q669 create row's POST posted, which is the id the recorded
        /// replies carry where the pin's `UUID.Random()` (293) put its own.
        generated: std::sync::Mutex<Option<Uuid>>,
        /// Every id the create forms posted during the row, in posting order:
        /// the shape facts the row records beside its token (`created_count`,
        /// `created_id_versions`) are compared against this list and not only
        /// published, because the answer comparison above tokenises the id away.
        created: std::sync::Mutex<Vec<Uuid>>,
    }

    impl CapsStub {
        /// The recorded reply for a posted form, or `None` for a form the row did
        /// not record.
        ///
        /// The exact form first, which is every form the Q643, Q644 and Q669 rows
        /// recorded except a create's. Then the one template that fits: a Q669
        /// create records the `updateexperienceinfo` form with
        /// `{created_public_id}` where the pin's random id went, and the id this
        /// side generated is not the pin's, so the form matches a template by its
        /// two halves and the middle has to be a uuid — a form that is not one
        /// does not match, and a row that posts a form the recording does not
        /// carry is served the 500 and fails on the answer rather than passing.
        ///
        /// Every reply is served with the token in the id this row posted, which
        /// is what a service that stored the create answers: the owned list in
        /// the `getagentexperiences` reply carries the id the handler generated
        /// and not the one the pin's run generated.
        fn lookup(&self, body: &str) -> Option<Vec<u8>> {
            let replies = self.replies.lock().unwrap();
            let recorded = replies.get(body).cloned().or_else(|| {
                replies.iter().find_map(|(form, reply)| {
                    let (prefix, suffix) = split_token(form)?;
                    if body.len() < prefix.len() + suffix.len() + 1 {
                        return None;
                    }
                    let middle = &body[prefix.len()..body.len() - suffix.len()];
                    if !body.starts_with(prefix) || !body.ends_with(suffix) {
                        return None;
                    }
                    Uuid::parse_str(middle).ok()?;
                    Some(reply.clone())
                })
            })?;
            drop(replies);
            Some(substitute_generated(
                &recorded,
                &self.generated.lock().unwrap(),
            ))
        }
    }

    impl CapsStub {
        async fn spawn(
            replies: HashMap<String, Vec<u8>>,
            groups: Vec<u8>,
        ) -> (Arc<CapsStub>, u16, tokio::task::JoinHandle<()>) {
            let stub = Arc::new(CapsStub {
                replies: std::sync::Mutex::new(replies),
                forms: std::sync::Mutex::new(Vec::new()),
                groups: std::sync::Mutex::new(groups),
                group_forms: std::sync::Mutex::new(Vec::new()),
                generated: std::sync::Mutex::new(None),
                created: std::sync::Mutex::new(Vec::new()),
            });
            let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let port = socket.local_addr().unwrap().port();
            let experience = Arc::clone(&stub);
            let served = Arc::clone(&stub);
            let app = axum::Router::new()
                .route(
                    "/experience",
                    axum::routing::post(move |body: String| {
                        let state = Arc::clone(&experience);
                        async move {
                            state.forms.lock().unwrap().push(body.clone());
                            if let Some(id) = state.created_id(&body) {
                                *state.generated.lock().unwrap() = Some(id);
                                state.created.lock().unwrap().push(id);
                            }
                            match state.lookup(&body) {
                                Some(reply) => (
                                    axum::http::StatusCode::OK,
                                    [(axum::http::header::CONTENT_TYPE, "application/xml")],
                                    reply,
                                ),
                                None => (
                                    axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                                    [(axum::http::header::CONTENT_TYPE, "application/xml")],
                                    Vec::new(),
                                ),
                            }
                        }
                    }),
                )
                .route(
                    "/groups",
                    axum::routing::post(move |body: String| {
                        let state = Arc::clone(&served);
                        async move {
                            state.group_forms.lock().unwrap().push(body);
                            let reply = state.groups.lock().unwrap().clone();
                            (
                                axum::http::StatusCode::OK,
                                [(axum::http::header::CONTENT_TYPE, "application/xml")],
                                reply,
                            )
                        }
                    }),
                );
            let task = tokio::spawn(async move { axum::serve(socket, app).await.unwrap() });
            (stub, port, task)
        }

        fn take_forms(&self) -> Vec<String> {
            std::mem::take(&mut *self.forms.lock().unwrap())
        }

        /// The id a create row's POST posted.
        ///
        /// Learned from a form the recording carries a token in, which is the
        /// only way to tell the two `updateexperienceinfo` posts apart: a create
        /// records its form with `{created_public_id}` where the pin's random id
        /// went, and an update's records the row's own id and carries no token.
        /// An update's id must not be tokenised, or the answer this side writes
        /// for the row's own experience loses the id the row is about.
        fn created_id(&self, body: &str) -> Option<Uuid> {
            self.replies
                .lock()
                .unwrap()
                .keys()
                .filter_map(|form| {
                    let (prefix, suffix) = split_token(form)?;
                    if !body.starts_with(prefix) || !body.ends_with(suffix) {
                        return None;
                    }
                    let middle = &body[prefix.len()..body.len() - suffix.len()];
                    if middle.is_empty() {
                        return None;
                    }
                    Uuid::parse_str(middle).ok()
                })
                .next()
        }

        fn generated(&self) -> Option<Uuid> {
            *self.generated.lock().unwrap()
        }

        fn created_ids(&self) -> Vec<Uuid> {
            self.created.lock().unwrap().clone()
        }
    }

    /// Every recorded row, replayed through the real path: `ExperienceCaps`
    /// over a client pointed at the recorded service and a groups client
    /// pointed at the recorded powers, driven through `service` with the
    /// recorded name, path, method, query and agent. The status, the content
    /// type, the whole body and its digest are compared with the pin's, and the
    /// forms the client posted are compared with the forms the pin's own
    /// connector posted for the same data — the pin's per-id reads, or the one
    /// coalesced read where deviation 4 says this side makes one.
    #[tokio::test]
    async fn every_recorded_cap_answers_the_pinned_bytes() {
        let fixture = caps_fixture();
        let cases = fixture["cases"].as_array().expect("the cases");
        assert!(!cases.is_empty(), "the capture recorded no case");
        let mut replayed = 0;
        for case in cases {
            let label = case["label"]
                .as_str()
                .unwrap_or_else(|| panic!("a recorded row without a label"));
            let wire = case["wire"].as_array().expect("the wire rows");
            let mut replies = HashMap::new();
            // The shapes a row's reads come in. Every one is served from the
            // reply map; each is selected only where the row says so. `pin` is a
            // read the pin's own module makes. `coalesced` is the single read
            // this side makes where the pin makes one per id (deviation 4), so a
            // row that recorded one is expected to post that and nothing else:
            // a client posting the pin's per-id forms instead would be served
            // all the same and would fail on the forms it posted. `gated` is a
            // read the pin's scene presence gate closes and this side's does not
            // (deviation 8); its forms are named by the row's own entry in
            // `NOT_REPRODUCED`, so a gated read never enters the selection here.
            // A call that threw on the pin's side records no form at all, and
            // none of them does.
            let mut pin_forms = Vec::new();
            let mut coalesced_forms = Vec::new();
            let mut gated_forms = Vec::new();
            for row in wire {
                assert!(
                    !row["threw"].as_bool().unwrap_or(false),
                    "{label}: the capture's own service call threw {}",
                    row["threw_type"].as_str().unwrap_or("?")
                );
                let form = row["form"]
                    .as_str()
                    .unwrap_or_else(|| panic!("{label}: a recorded service call with no form"));
                let reply = row["reply"]
                    .as_str()
                    .unwrap_or_else(|| panic!("{label}: a recorded call with no reply"));
                replies.insert(form.to_owned(), hex(reply));
                match row["shape"]
                    .as_str()
                    .unwrap_or_else(|| panic!("{label}: a recorded call with no shape"))
                {
                    "pin" => pin_forms.push(form.to_owned()),
                    "coalesced" => coalesced_forms.push(form.to_owned()),
                    "gated" => gated_forms.push(form.to_owned()),
                    other => panic!("{label}: an unknown wire shape {other}"),
                }
            }
            let powers = case["group_powers"]
                .as_object()
                .unwrap_or_else(|| panic!("{label}: no group powers object"))
                .clone();
            let (stub, port, task) = CapsStub::spawn(replies, groups_document(&powers)).await;
            let config = Config::parse(&format!(
                "[Modules]\nExperienceServices = RemoteExperienceServicesConnector\n\
                 [ExperienceService]\nExperienceServerURI = http://127.0.0.1:{port}\n\
                 [Groups]\nEnabled = true\nModule = Groups Module V2\n\
                 ServicesConnectorModule = Groups Remote Service Connector\n\
                 GroupsServerURI = http://127.0.0.1:{port}\n"
            ))
            .unwrap();
            let client = ExperienceClient::open(&config).await.unwrap();
            assert!(client.enabled(), "{label}: the connector did not open");
            let groups = GroupsClient::from_config(&config).unwrap();
            // The powers the capture recorded are the powers the groups reader
            // answers for the body this test serves, so the case data and the
            // wire agree before a byte is compared.
            let mut want = std::collections::BTreeMap::new();
            for (group, value) in &powers {
                want.insert(
                    Uuid::parse_str(group).unwrap_or_else(|_| panic!("{label}: a group id")),
                    value.as_u64().expect("a power mask"),
                );
            }
            assert_eq!(
                &groups.memberships(client_agent(case)).await.unwrap(),
                &want,
                "{label}: the groups reader did not answer the recorded powers"
            );
            // Q644: the `GetExperiences` rows are answered from the
            // connect-time permission cache, so where the pin's `OnNewClient`
            // filled it (`cache_seen`), the fill the login runs happens here
            // before the request, and the row's own recorded wire — the pin's
            // connector's form and the pin's served handler's reply — serves
            // it. The rows whose cap reads no permission need no fill: the pin
            // filled their caches too, but nothing in their answers reads one,
            // and the wire records no fill form for them to serve.
            let fill_client = client.clone();
            let caps = Arc::new(ExperienceCaps::new(client, groups));
            if case["cap"].as_str() == Some("GetExperiences")
                && case["cache_seen"].as_bool().unwrap_or(false)
            {
                fill_client.fill_permissions(client_agent(case)).await;
            }
            let answer = (caps.service())(CapExchange {
                name: case["cap"].as_str().expect("a cap").to_owned(),
                path: case["path"].as_str().expect("a path").to_owned(),
                method: case["method"].as_str().expect("a method").to_owned(),
                query: case["query"].as_str().expect("a query").to_owned(),
                range: None,
                body: Vec::new(),
                agent_id: client_agent(case),
                peer: None,
            })
            .await;
            // What this row is expected to answer and to post, and the note
            // that goes on every failure. A row on `NOT_REPRODUCED` answers and
            // posts what that table says; a row whose handler threw answers the
            // 500 the pin's layer answers that throw produces and writes no
            // body; every other row answers its own recorded bytes with the
            // forms the capture recorded for it.
            let found = NOT_REPRODUCED.iter().find(|(row, _, _)| *row == label);
            assert!(
                gated_forms.is_empty() || found.is_some(),
                "{label}: the capture recorded a presence-gated read on a row \
                 that is not on NOT_REPRODUCED"
            );
            let thrown = case["threw"].as_bool().unwrap_or(false);
            let note = match found {
                Some((_, why, _)) => format!(" — {why}"),
                None if thrown => format!(
                    " — the pin's handler threw {} and its layer answered the 500",
                    case["threw_type"].as_str().unwrap_or("?")
                ),
                None => String::new(),
            };
            let recorded_forms = if coalesced_forms.is_empty() {
                pin_forms
            } else {
                coalesced_forms
            };
            // The two rows whose pinned handler threw record status 200 and no
            // body, because the oracle runs the handler in-process and Robust's
            // HTTP layer is not in the loop: the response keeps its default
            // status and the handler returns no bytes. The 500 asserted below is
            // therefore read off the pin's layer and not taken from the capture,
            // and deviation 9 in docs/found/Q643.md says so. `BaseHttpServer.cs`
            // at Pin10: `OnRequest` 559 hands every request to `HandleRequest`
            // 591, whose stream-handler dispatch at 724 has no `catch` of its
            // own before 852, so a handler's throw reaches the
            // `catch (Exception e)` at 870, which sets
            // `StatusCode = (int)HttpStatusCode.InternalServerError` at 875,
            // takes `responseData` from `response.RawBuffer` at 876 and sends at
            // 877. The body is empty because
            // `GetExperienceInfoGetHandler.ProcessRequest` 1304–1348 builds its
            // string in a local and returns the bytes only at 1347, so both
            // throws — the `foreach` over a null `GetValues` at 1314 and
            // `UUID.Parse` at 1316 — precede any write to the response.
            let want_status = if thrown && found.is_none() {
                500u16
            } else {
                case["status"].as_u64().expect("a status") as u16
            };
            let want_body = match found.map(|(_, _, stands_in)| stands_in) {
                Some(StandsIn::Captured(other)) => recorded_body(cases, other).to_owned(),
                Some(StandsIn::Written { body, .. }) => (*body).to_owned(),
                None if thrown => String::new(),
                None => case["body"].as_str().expect("a body").to_owned(),
            };
            let want_forms = match found.map(|(_, _, stands_in)| stands_in) {
                Some(StandsIn::Written { forms, .. }) => {
                    forms.iter().map(|form| (*form).to_owned()).collect()
                }
                // `permissions agent never seen` (Q644): the pin's module
                // posts nothing on this row — its handler reads the cache
                // `OnNewClient` never filled (`cache_call` is null) — and
                // neither does this side now. The wire records the form
                // because Q643's per-request read posted it; the row answers
                // the pin's own bytes with no form posted.
                _ if case["cap"].as_str() == Some("GetExperiences")
                    && !case["cache_seen"].as_bool().unwrap_or(false) =>
                {
                    Vec::new()
                }
                _ => recorded_forms,
            };

            let posted = stub.take_forms();
            assert_eq!(posted, want_forms, "{label}: the forms posted differ{note}");
            assert!(answer.handled, "{label}: the cap was not handled{note}");
            assert_eq!(
                answer.status.as_u16(),
                want_status,
                "{label}: the status differs{note}"
            );
            assert_eq!(
                answer.content_type,
                case["content_type"].as_str().expect("a content type"),
                "{label}: the content type differs{note}"
            );
            let text = String::from_utf8(answer.body.clone()).expect("a UTF-8 body");
            assert_eq!(text, want_body, "{label}: the body differs{note}");
            // The length and the digest are the row's own only where the row is
            // the row: a substituted body has no recorded length or digest.
            if found.is_none() && !thrown {
                assert_eq!(
                    text.len(),
                    case["body_length"].as_u64().expect("a length") as usize,
                    "{label}: the body length differs{note}"
                );
                let sha: String = sha2::Sha256::digest(&answer.body)
                    .iter()
                    .map(|byte| format!("{byte:02x}"))
                    .collect();
                assert_eq!(
                    sha,
                    case["body_sha256"].as_str().expect("a digest"),
                    "{label}: the digest differs{note}"
                );
            }
            task.abort();
            replayed += 1;
        }
        assert_eq!(replayed, cases.len(), "not every recorded row ran");
    }

    fn client_agent(case: &Value) -> Uuid {
        Uuid::parse_str(case["agent"].as_str().expect("an agent"))
            .unwrap_or_else(|_| panic!("a recorded agent that is not a uuid"))
    }

    // ---- ExperiencePreferences (Q644) ----

    const PREFS_AGENT: &str = "11111111-1111-4111-8111-111111111111";
    const PREFS_PATH: &str = "/caps/00000000-0000-4000-8000-000000000643";
    const PREFS_ALLOWED: &str = "66666666-6666-4666-8666-666666666666";
    const PREFS_BLOCKED: &str = "77777777-7777-4777-8777-777777777777";

    /// The config the replay rows run over, as a helper: the connector open
    /// over a stub, the groups section the caps constructor reads.
    fn prefs_config(port: u16) -> Config {
        Config::parse(&format!(
            "[Modules]\nExperienceServices = RemoteExperienceServicesConnector\n\
             [ExperienceService]\nExperienceServerURI = http://127.0.0.1:{port}\n\
             [Groups]\nEnabled = true\nModule = Groups Module V2\n\
             ServicesConnectorModule = Groups Remote Service Connector\n\
             GroupsServerURI = http://127.0.0.1:{port}\n"
        ))
        .unwrap()
    }

    async fn prefs_caps(
        replies: HashMap<String, Vec<u8>>,
    ) -> (
        Arc<ExperienceCaps>,
        ExperienceClient,
        tokio::task::JoinHandle<()>,
    ) {
        let (_stub, port, task) =
            CapsStub::spawn(replies, groups_document(&serde_json::Map::new())).await;
        let config = prefs_config(port);
        let client = ExperienceClient::open(&config).await.unwrap();
        assert!(client.enabled(), "the connector did not open");
        let groups = GroupsClient::from_config(&config).unwrap();
        (
            Arc::new(ExperienceCaps::new(client.clone(), groups)),
            client,
            task,
        )
    }

    fn prefs_exchange(method: &str, query: &str, agent: &str) -> CapExchange {
        CapExchange {
            name: EXPERIENCE_PREFERENCES.to_owned(),
            path: PREFS_PATH.to_owned(),
            method: method.to_owned(),
            query: query.to_owned(),
            range: None,
            body: Vec::new(),
            agent_id: Uuid::parse_str(agent).unwrap(),
            peer: None,
        }
    }

    /// 169-188's dispatch: GET is the cache's read, PUT and DELETE are the two
    /// write arms Q669 ports and the listener routes to them, and every other
    /// method takes the default branch's 405 with no body. A dispatch that read
    /// the cache on PUT, let POST fall through to the miss, or sent a write arm
    /// to the 404 goes red here. What each write arm answers is the Q669
    /// capture's subject and not this row's: this one pins that the three arms
    /// are reached and the fourth is not.
    #[tokio::test]
    async fn the_preferences_cap_dispatches_the_methods_the_pin_dispatches() {
        let (caps, _client, task) = prefs_caps(HashMap::new()).await;
        for method in ["PUT", "DELETE"] {
            let answer = (caps.service())(prefs_exchange(method, PREFS_ALLOWED, PREFS_AGENT)).await;
            assert!(
                answer.handled,
                "{method}: the dispatch does not reach the arm"
            );
            assert_ne!(
                answer.status.as_u16(),
                404,
                "{method}: the arm answered the miss instead of its own answer"
            );
        }
        for method in ["POST", "HEAD", "PATCH", "OPTIONS"] {
            let answer = (caps.service())(prefs_exchange(method, PREFS_ALLOWED, PREFS_AGENT)).await;
            assert!(answer.handled, "{method}: the default branch answers");
            assert_eq!(
                answer.status.as_u16(),
                405,
                "{method}: the default branch sets 405"
            );
            assert!(answer.body.is_empty(), "{method}: the 405 carries no body");
            assert_eq!(answer.content_type, CONTENT_TYPE);
        }
        task.abort();
    }

    /// Deviation 1's gate on the name: a region that never opened the
    /// connector registered no path, and the name misses like any other
    /// unregistered one — before the dispatch reads a method.
    #[tokio::test]
    async fn the_preferences_cap_misses_when_the_connector_is_off() {
        let config = Config::parse("[Modules]\n").unwrap();
        let client = ExperienceClient::open(&config).await.unwrap();
        assert!(!client.enabled());
        let groups = GroupsClient::from_config(&config).unwrap();
        let caps = Arc::new(ExperienceCaps::new(client, groups));
        let answer = (caps.service())(prefs_exchange("GET", PREFS_ALLOWED, PREFS_AGENT)).await;
        assert!(!answer.handled, "the unregistered name misses");
        assert_eq!(answer.status.as_u16(), 404);
    }

    /// 213-238's GET over a filled cache. The id is the whole query and goes
    /// through the loose static `UUID.Parse`, so the compact spelling and the
    /// one carrying a tail both answer the parsed dashed id; a malformed value
    /// and the empty query take the registered handler's own catch's 500 with
    /// no body; a query that carries the path makes the pin's `Split` answer
    /// three parts and the handler writes nothing, the empty 200; and an
    /// experience the entry does not hold answers `<undef />` in both arrays
    /// with the 200. A handler that read a `key=value` term, trimmed the tail,
    /// or answered the miss for `None` goes red on one of these.
    #[tokio::test]
    async fn the_preferences_get_answers_the_cache_for_the_id_the_query_names() {
        let form = format!("METHOD=getpermissions&agent_id={PREFS_AGENT}");
        let mut replies = HashMap::new();
        replies.insert(
            form,
            b"<?xml version=\"1.0\"?>\n<ServerResponse>\n\
              <uuid_0>66666666-6666-4666-8666-666666666666</uuid_0>\n\
              <perm_0>True</perm_0>\n\
              <uuid_1>77777777-7777-4777-8777-777777777777</uuid_1>\n\
              <perm_1>False</perm_1>\n\
              </ServerResponse>"
                .to_vec(),
        );
        let (caps, client, task) = prefs_caps(replies).await;
        // The login's fill has run, so the cache holds the agent's entry.
        client
            .fill_permissions(Uuid::parse_str(PREFS_AGENT).unwrap())
            .await;

        let allowed_body = format!(
            "<llsd><map><key>blocked</key><array><undef /></array>\
             <key>experiences</key><array><uuid>{PREFS_ALLOWED}</uuid></array></map></llsd>"
        );
        let blocked_body = format!(
            "<llsd><map><key>blocked</key><array><uuid>{PREFS_BLOCKED}</uuid></array>\
             <key>experiences</key><array><undef /></array></map></llsd>"
        );
        let none_body = "<llsd><map><key>blocked</key><array><undef /></array>\
             <key>experiences</key><array><undef /></array></map></llsd>"
            .to_owned();

        // The allowed experience: the id under `experiences`, undef under
        // `blocked`, the 200 and the layer's content type.
        let answer = (caps.service())(prefs_exchange("GET", PREFS_ALLOWED, PREFS_AGENT)).await;
        assert!(answer.handled);
        assert_eq!(answer.status.as_u16(), 200);
        assert_eq!(answer.content_type, CONTENT_TYPE);
        assert_eq!(
            String::from_utf8_lossy(&answer.body),
            allowed_body,
            "the allowed answer differs"
        );
        // The blocked experience: the other way round.
        let answer = (caps.service())(prefs_exchange("GET", PREFS_BLOCKED, PREFS_AGENT)).await;
        assert_eq!(answer.status.as_u16(), 200);
        assert_eq!(
            String::from_utf8_lossy(&answer.body),
            blocked_body,
            "the blocked answer differs"
        );
        // The compact spelling: the answer carries the parsed dashed id, the
        // id the pin's `UUID.Parse` wrote.
        let answer = (caps.service())(prefs_exchange(
            "GET",
            &PREFS_ALLOWED.replace('-', ""),
            PREFS_AGENT,
        ))
        .await;
        assert_eq!(
            String::from_utf8_lossy(&answer.body),
            allowed_body,
            "the compact spelling did not answer the parsed dashed id"
        );
        // The spelling carrying a tail: the parse ignores the tail.
        let answer = (caps.service())(prefs_exchange(
            "GET",
            &format!("{PREFS_ALLOWED}tail"),
            PREFS_AGENT,
        ))
        .await;
        assert_eq!(
            String::from_utf8_lossy(&answer.body),
            allowed_body,
            "the tail was not ignored"
        );
        // An experience the entry does not hold: both arrays undef, the 200.
        let answer = (caps.service())(prefs_exchange(
            "GET",
            "99999999-9999-4999-8999-999999999999",
            PREFS_AGENT,
        ))
        .await;
        assert_eq!(answer.status.as_u16(), 200);
        assert_eq!(
            String::from_utf8_lossy(&answer.body),
            none_body,
            "the not-held answer differs"
        );
        // The malformed value and the empty query: `UUID.Parse` throws and
        // the registered handler's catch answers the 500 with no body.
        for query in ["not-a-uuid", ""] {
            let answer = (caps.service())(prefs_exchange("GET", query, PREFS_AGENT)).await;
            assert!(answer.handled, "the throw is the handler's own answer");
            assert_eq!(
                answer.status.as_u16(),
                500,
                "the malformed query {query:?} did not answer the 500"
            );
            assert!(answer.body.is_empty(), "the 500 carries no body");
        }
        // The query carrying the path: the pin's `Split` answers three parts
        // and the handler writes nothing — the empty 200.
        let answer = (caps.service())(prefs_exchange(
            "GET",
            &format!("{PREFS_PATH}?{PREFS_ALLOWED}"),
            PREFS_AGENT,
        ))
        .await;
        assert!(answer.handled);
        assert_eq!(answer.status.as_u16(), 200);
        assert!(
            answer.body.is_empty(),
            "the three-part split wrote nothing, got {}",
            String::from_utf8_lossy(&answer.body)
        );
        task.abort();
    }

    // ---- the preferences replay (Q644) ----

    /// `fixtures/experience/preferences.json` with its pin: the permission
    /// cache's rows and the `ExperiencePreferences` handler over it, recorded
    /// by `cargo xtask experience preferences-generate` from the pinned
    /// module's own cache, its own registered `SimpleStreamHandler` and its
    /// own connector over its own served post handler.
    fn preferences_fixture() -> Value {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/experience/preferences.json"
        );
        let fixture: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        assert_eq!(
            fixture["pin"],
            ferroan_http::REFERENCE_TRANQUILLITY_REVISION
        );
        assert_eq!(fixture["backend"], serde_json::json!("in-process"));
        fixture
    }

    /// The served-post stub the preference replay runs over: a queue of the
    /// row's own recorded (form, reply) pairs, answered in the order the steps
    /// post them, so a refill's two fills are served the two replies each. A
    /// pair whose reply the capture records as null is the failed post — the
    /// service threw behind it — and the stub answers the 500 the layer's
    /// catch produced, which is the failure the Rust fill folds. A post whose
    /// form is not in the queue answers the same 500 and lands in the posted
    /// log, so a port that read the service where the pin reads its cache
    /// goes red on the log rather than being served a reply it should not get.
    struct PrefStub {
        queue: std::sync::Mutex<Vec<(String, Option<Vec<u8>>)>>,
        posted: std::sync::Mutex<Vec<String>>,
    }

    impl PrefStub {
        async fn spawn(
            queue: Vec<(String, Option<Vec<u8>>)>,
        ) -> (Arc<PrefStub>, u16, tokio::task::JoinHandle<()>) {
            let stub = Arc::new(PrefStub {
                queue: std::sync::Mutex::new(queue),
                posted: std::sync::Mutex::new(Vec::new()),
            });
            let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let port = socket.local_addr().unwrap().port();
            let state = Arc::clone(&stub);
            let app = axum::Router::new().route(
                "/experience",
                axum::routing::post(move |body: String| {
                    let state = Arc::clone(&state);
                    async move {
                        state.posted.lock().unwrap().push(body.clone());
                        let mut queue = state.queue.lock().unwrap();
                        let Some(index) = queue.iter().position(|(form, _)| *form == body) else {
                            return (
                                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                                [(axum::http::header::CONTENT_TYPE, "application/xml")],
                                Vec::new(),
                            );
                        };
                        match queue.remove(index).1 {
                            Some(reply) => (
                                axum::http::StatusCode::OK,
                                [(axum::http::header::CONTENT_TYPE, "application/xml")],
                                reply,
                            ),
                            None => (
                                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                                [(axum::http::header::CONTENT_TYPE, "application/xml")],
                                Vec::new(),
                            ),
                        }
                    }
                }),
            );
            let task = tokio::spawn(async move { axum::serve(socket, app).await.unwrap() });
            (stub, port, task)
        }

        fn take_posted(&self) -> Vec<String> {
            std::mem::take(&mut *self.posted.lock().unwrap())
        }
    }

    /// The path the replay's exchanges carry. The capture's registered path
    /// is `UUID.Random()` per run, so the one row whose query carries the path
    /// records it as the `{registered_path}` token and the replay substitutes
    /// this; the handler's split counts on the token's occurrences exactly as
    /// the pin's does on its own.
    const PREF_REPLAY_PATH: &str = "/caps/00000000-0000-4000-8000-000000000643";

    fn pref_uuid(text: &Value, field: &str, label: &str) -> Uuid {
        Uuid::parse_str(
            text[field]
                .as_str()
                .unwrap_or_else(|| panic!("{label}: a {field}")),
        )
        .unwrap_or_else(|_| panic!("{label}: a {field} that is not a uuid"))
    }

    /// The recorded lists against the cache's own reads, in order: the cap's
    /// `foreach` enumerates the pin's insertion order, and a port that
    /// reordered, merged or dropped a row answers a different array.
    fn check_preference_lists(caps: &ExperienceCaps, agent: Uuid, step: &Value, label: &str) {
        let want_allowed: Vec<Uuid> = step["allowed"]
            .as_array()
            .unwrap_or_else(|| panic!("{label}: no allowed list"))
            .iter()
            .enumerate()
            .map(|(index, id)| {
                Uuid::parse_str(
                    id.as_str()
                        .unwrap_or_else(|| panic!("{label}: an allowed id")),
                )
                .unwrap_or_else(|_| panic!("{label}: allowed id {index} is not a uuid"))
            })
            .collect();
        let want_blocked: Vec<Uuid> = step["blocked"]
            .as_array()
            .unwrap_or_else(|| panic!("{label}: no blocked list"))
            .iter()
            .enumerate()
            .map(|(index, id)| {
                Uuid::parse_str(
                    id.as_str()
                        .unwrap_or_else(|| panic!("{label}: a blocked id")),
                )
                .unwrap_or_else(|_| panic!("{label}: blocked id {index} is not a uuid"))
            })
            .collect();
        assert_eq!(
            caps.allowed_experiences(agent),
            want_allowed,
            "{label}: the allowed list differs"
        );
        assert_eq!(
            caps.blocked_experiences(agent),
            want_blocked,
            "{label}: the blocked list differs"
        );
    }

    /// Every recorded preference row, replayed through the real path: one
    /// module's story per row, walked step by step over `ExperienceCaps` and
    /// the client behind it, served the pin's own wire. The fill posts the
    /// pin's form and leaves the pin's lists; the set returns the pin's bool,
    /// posts the pin's form and leaves the pin's lists; the GET and the
    /// dispatch answer the registered handler's own status, content type, body
    /// and digest with nothing posted; the permission and list steps read the
    /// cache's own answers. A port that filled lazily, merged a refill, wrote
    /// on a refused update, reordered an entry or answered the miss for `None`
    /// goes red on the row it diverges from.
    #[tokio::test]
    async fn every_recorded_preference_step_answers_the_pinned_values() {
        let fixture = preferences_fixture();
        let cases = fixture["cases"].as_array().expect("the cases");
        assert_eq!(cases.len(), 20, "the recorded row count");
        let mut replayed = 0;
        for case in cases {
            let label = case["label"]
                .as_str()
                .unwrap_or_else(|| panic!("a recorded row without a label"));
            assert!(
                !case["presence"].as_bool().expect("a presence flag"),
                "{label}: the script branch is Q721's; a recorded row with a \
                 presence answers a script call this row does not record"
            );
            assert!(
                case["path_is_caps_uuid"].as_bool().expect("a path shape"),
                "{label}: the registered path is not the pin's `/caps/` over \
                 `UUID.Random()` shape"
            );
            // The queue: the row's own recorded wire, in the order its steps
            // post it. A null reply is the failed post, served the 500. A
            // null form is the transport failure — the connector's own throw
            // against a dead endpoint — which queues nothing: the stub's miss
            // answers the error the failed fill folds, and the form it posted
            // is compared with the row's successful fill at the step.
            let mut queue = Vec::new();
            for step in case["steps"].as_array().expect("the steps") {
                let kind = step["kind"].as_str().expect("a kind");
                if let Some(wire) = step.get("wire") {
                    let Some(form) = wire["form"].as_str() else {
                        assert!(
                            wire["threw"].as_bool().expect("a threw flag"),
                            "{label}: the {kind} step recorded no form and no throw"
                        );
                        continue;
                    };
                    assert_eq!(
                        wire["posts"].as_u64().expect("a post count"),
                        1,
                        "{label}: the {kind} step's wire recorded {} posts",
                        wire["posts"].as_u64().expect("a post count")
                    );
                    match wire["reply"].as_str() {
                        Some(reply) => queue.push((form.to_owned(), Some(hex(reply)))),
                        None => {
                            assert!(
                                wire["threw"].as_bool().expect("a threw flag"),
                                "{label}: the {kind} step recorded no reply and no throw"
                            );
                            queue.push((form.to_owned(), None));
                        }
                    }
                }
            }
            let (stub, port, task) = PrefStub::spawn(queue).await;
            let config = Config::parse(&format!(
                "[Modules]\nExperienceServices = RemoteExperienceServicesConnector\n\
                 [ExperienceService]\nExperienceServerURI = http://127.0.0.1:{port}\n"
            ))
            .unwrap();
            let client = ExperienceClient::open(&config).await.unwrap();
            assert!(client.enabled(), "{label}: the connector did not open");
            let groups = GroupsClient::from_config(&config).unwrap();
            let caps = Arc::new(ExperienceCaps::new(client.clone(), groups));
            let agent = pref_uuid(case, "agent", label);
            // The form the row's first successful fill recorded, which the
            // connector builds the same way for every fill of the agent — the
            // form a failed fill posts, against the dead endpoint's stand-in.
            let mut row_fill_form: Option<String> = None;

            for step in case["steps"].as_array().expect("the steps") {
                let kind = step["kind"].as_str().expect("a kind");
                let step_label = format!("{label} ({kind})");
                match kind {
                    "fill" => {
                        client.fill_permissions(agent).await;
                        let posted = stub.take_posted();
                        assert_eq!(
                            posted.len(),
                            1,
                            "{step_label}: the fill posted {} forms",
                            posted.len()
                        );
                        match step["wire"]["form"].as_str() {
                            None => assert_eq!(
                                posted[0],
                                row_fill_form.as_deref().unwrap_or_else(|| panic!(
                                    "{label}: a failed fill in a row that recorded no \
                                     successful fill form"
                                )),
                                "{step_label}: the failed fill posted a different form \
                                 than the row's successful fill"
                            ),
                            Some(form) => {
                                assert_eq!(
                                    posted[0], form,
                                    "{step_label}: the fill posted a different form"
                                );
                                row_fill_form.get_or_insert_with(|| form.to_owned());
                            }
                        }
                        check_preference_lists(&caps, agent, step, &step_label);
                    }
                    "set" => {
                        let experience = pref_uuid(step, "experience", &step_label);
                        let allow = step["allow"].as_bool().expect("an allow flag");
                        let returned = caps
                            .set_experience_permissions(agent, experience, allow)
                            .await
                            .unwrap_or_else(|error| {
                                panic!("{step_label}: the set failed: {error}")
                            });
                        assert_eq!(
                            returned,
                            step["returned"].as_bool().expect("a recorded return"),
                            "{step_label}: the set returned differently"
                        );
                        assert_eq!(
                            stub.take_posted(),
                            vec![
                                step["wire"]["form"]
                                    .as_str()
                                    .expect("a set form")
                                    .to_owned()
                            ],
                            "{step_label}: the set posted a different form"
                        );
                        check_preference_lists(&caps, agent, step, &step_label);
                    }
                    "get" | "dispatch" => {
                        let query = step["query"]
                            .as_str()
                            .expect("a query")
                            .replace("{registered_path}", PREF_REPLAY_PATH);
                        let answer = (caps.service())(CapExchange {
                            name: EXPERIENCE_PREFERENCES.to_owned(),
                            path: PREF_REPLAY_PATH.to_owned(),
                            method: step["method"].as_str().expect("a method").to_owned(),
                            query,
                            range: None,
                            body: Vec::new(),
                            agent_id: agent,
                            peer: None,
                        })
                        .await;
                        assert!(answer.handled, "{step_label}: the handler did not answer");
                        assert_eq!(
                            answer.status.as_u16(),
                            step["status"].as_u64().expect("a status") as u16,
                            "{step_label}: the status differs"
                        );
                        assert_eq!(
                            answer.content_type,
                            step["content_type"].as_str().expect("a content type"),
                            "{step_label}: the content type differs"
                        );
                        let want = step["body"].as_str().unwrap_or("").to_owned();
                        let text = String::from_utf8(answer.body.clone()).expect("a UTF-8 body");
                        assert_eq!(text, want, "{step_label}: the body differs");
                        assert_eq!(
                            text.len(),
                            step["body_length"].as_u64().expect("a length") as usize,
                            "{step_label}: the body length differs"
                        );
                        match step["body_sha256"].as_str() {
                            Some(sha) => {
                                let digest: String = sha2::Sha256::digest(&answer.body)
                                    .iter()
                                    .map(|byte| format!("{byte:02x}"))
                                    .collect();
                                assert_eq!(digest, sha, "{step_label}: the digest differs");
                            }
                            None => assert!(
                                answer.body.is_empty(),
                                "{step_label}: the unwritten body answered bytes"
                            ),
                        }
                        assert!(
                            stub.take_posted().is_empty(),
                            "{step_label}: a cache read posted a service call"
                        );
                    }
                    "permission" => {
                        let experience = pref_uuid(step, "experience", &step_label);
                        let got = match caps.get_experience_permission(agent, experience) {
                            ExperiencePermission::Allowed => "Allowed",
                            ExperiencePermission::Blocked => "Blocked",
                            ExperiencePermission::None => "None",
                        };
                        assert_eq!(
                            got,
                            step["answer"].as_str().expect("an answer"),
                            "{step_label}: the permission differs"
                        );
                        assert!(
                            stub.take_posted().is_empty(),
                            "{step_label}: a permission read posted a service call"
                        );
                    }
                    "lists" => {
                        check_preference_lists(&caps, agent, step, &step_label);
                        assert!(
                            stub.take_posted().is_empty(),
                            "{step_label}: a list read posted a service call"
                        );
                    }
                    "get_experiences" => {
                        let answer = (caps.service())(CapExchange {
                            name: GET_EXPERIENCES.to_owned(),
                            path: PREF_REPLAY_PATH.to_owned(),
                            method: "GET".to_owned(),
                            query: String::new(),
                            range: None,
                            body: Vec::new(),
                            agent_id: agent,
                            peer: None,
                        })
                        .await;
                        assert!(answer.handled, "{step_label}: the cap did not answer");
                        assert_eq!(
                            answer.status.as_u16(),
                            step["status"].as_u64().expect("a status") as u16,
                            "{step_label}: the status differs"
                        );
                        let text = String::from_utf8(answer.body.clone()).expect("a UTF-8 body");
                        assert_eq!(
                            text,
                            step["body"].as_str().expect("a body"),
                            "{step_label}: the body differs"
                        );
                        let digest: String = sha2::Sha256::digest(&answer.body)
                            .iter()
                            .map(|byte| format!("{byte:02x}"))
                            .collect();
                        assert_eq!(
                            digest,
                            step["body_sha256"].as_str().expect("a digest"),
                            "{step_label}: the digest differs"
                        );
                        assert!(
                            stub.take_posted().is_empty(),
                            "{step_label}: the cap posted a service call"
                        );
                    }
                    other => panic!("{label}: an unknown step kind {other}"),
                }
            }
            task.abort();
            replayed += 1;
        }
        assert_eq!(replayed, cases.len(), "not every recorded row ran");
    }

    // ---- Q721's block cause ----

    /// The loopback experience service one Q721 case is answered by: every post
    /// gets the reply [`Self::set_reply`] last set. It answers whatever form
    /// arrives and keeps none, because the form the connector posts is Q644's
    /// and the replay above pins it byte for byte; what this test is about is
    /// what the handler does with the **answer**, and a stub that answered by
    /// form would tie the two together and hide a hop that fired for the wrong
    /// Experience.
    struct RevokeStub {
        reply: std::sync::Mutex<Vec<u8>>,
        /// How many POSTs the service answered over the whole case (Q721's
        /// review FIX A). A PUT refused against the bound must never reach here:
        /// the place is reserved **before** `SetExperiencePermissions`' write at
        /// 369, so a block the region cannot walk was never stored either and no
        /// later cause has to clean up after a confirmed block that did not run.
        writes: std::sync::atomic::AtomicUsize,
    }

    impl RevokeStub {
        async fn spawn(reply: &[u8]) -> (Arc<RevokeStub>, u16, tokio::task::JoinHandle<()>) {
            let stub = Arc::new(RevokeStub {
                reply: std::sync::Mutex::new(reply.to_vec()),
                writes: std::sync::atomic::AtomicUsize::new(0),
            });
            let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let port = socket.local_addr().unwrap().port();
            let state = Arc::clone(&stub);
            let app = axum::Router::new().route(
                "/experience",
                axum::routing::post(move |_body: String| {
                    let state = Arc::clone(&state);
                    async move {
                        state
                            .writes
                            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                        let reply = state.reply.lock().unwrap().clone();
                        (
                            axum::http::StatusCode::OK,
                            [(axum::http::header::CONTENT_TYPE, "application/xml")],
                            reply,
                        )
                    }
                }),
            );
            let task = tokio::spawn(async move { axum::serve(socket, app).await.unwrap() });
            (stub, port, task)
        }

        fn set_reply(&self, reply: &[u8]) {
            *self.reply.lock().unwrap() = reply.to_vec();
        }

        /// How many blocks the service was asked to store over the whole case.
        fn writes(&self) -> usize {
            self.writes.load(std::sync::atomic::Ordering::SeqCst)
        }
    }

    /// The block cause's hop, recorded instead of posted. The walk's door is a
    /// [`ferroan_scene::TerrainFrame`] this test does not run — the scene crate
    /// runs it, and `frame/tests/experience_revoke.rs` drives the walk itself —
    /// so what this records is the one fact the region owns: that the hop fired,
    /// for whom, and for which Experience.
    struct RecordingRevoke {
        posts: std::sync::Mutex<Vec<(Uuid, Uuid)>>,
        /// What the next post answers (Q721's review FIX 2), so a case can drive
        /// the walk's own outcomes through the real PUT and not through a
        /// hand-built frame.
        answer: std::sync::Mutex<RevokeWalk>,
    }

    impl Default for RecordingRevoke {
        fn default() -> Self {
            Self {
                posts: std::sync::Mutex::new(Vec::new()),
                answer: std::sync::Mutex::new(RevokeWalk::Walked),
            }
        }
    }

    impl RecordingRevoke {
        fn take(&self) -> Vec<(Uuid, Uuid)> {
            std::mem::take(&mut *self.posts.lock().unwrap())
        }

        fn answer_with(&self, answer: RevokeWalk) {
            *self.answer.lock().unwrap() = answer;
        }
    }

    impl RevokeScene for RecordingRevoke {
        fn experience_revoke(
            &self,
            agent: Uuid,
            experience: Uuid,
            reservation: Reservation,
        ) -> Pin<Box<dyn Future<Output = Result<RevokeWalk, TerrainError>> + Send + '_>> {
            self.posts.lock().unwrap().push((agent, experience));
            let answer = *self.answer.lock().unwrap();
            // This double answers the walk at once, so the place is given back
            // before the caller ever awaits: that is the dispatch arm's order
            // (`reply.send` then `drop(reservation)`) with no time between the
            // two, and it is why no case here can fill the bound with
            // [`RecordingRevoke`]. [`HoldingRevoke`] holds the walk and holds the
            // place with it.
            drop(reservation);
            Box::pin(std::future::ready(Ok(answer)))
        }
    }

    /// The service's reply to a stored write, from
    /// `fixtures/experience/connector.json`'s `allow first` row: the `<result>`
    /// is what `UpdateExperiencePermissions` (99-110) reads, so a block the
    /// service stored is a block the pin recorded and not a synthesised one.
    const STORED: &str = concat!(
        "<?xml version=\"1.0\"?>\n<ServerResponse>\n  <result>Success</result>\n",
        "</ServerResponse>"
    );

    /// The same reply with a refused write, from the capture's `forget missing`
    /// row: 370's `if(updated)` false, so 377 is never reached.
    const REFUSED: &str = concat!(
        "<?xml version=\"1.0\"?>\n<ServerResponse>\n  <result>Failure</result>\n",
        "</ServerResponse>"
    );

    /// The PUT the viewer sends: one key, the Experience, and a map whose
    /// `permission` 255 compares ordinally with `"Allow"`.
    async fn put(
        caps: &Arc<ExperienceCaps>,
        agent: Uuid,
        experience: Uuid,
        permission: &str,
    ) -> CapAnswer {
        let body = format!(
            "<llsd><map><key>{experience}</key><map><key>permission</key>\
             <string>{permission}</string></map></map></llsd>"
        )
        .into_bytes();
        (caps.service())(CapExchange {
            name: EXPERIENCE_PREFERENCES.to_owned(),
            path: format!("/caps/{EXPERIENCE_PREFERENCES}"),
            method: "PUT".to_owned(),
            query: String::new(),
            range: None,
            body,
            agent_id: agent,
            peer: None,
        })
        .await
    }

    /// The `ferroan_limit_hits_total` count for one limit id under one action,
    /// read off [`ferroan_diag::metrics`] the way `experience.rs`'s and
    /// `create_region.rs`'s own readers do. A bound that refuses has to leave a
    /// readout, so a case that asserts a refusal asserts the counter beside the
    /// answer and not the answer alone.
    fn limit_hits(limit: &str, action: &str) -> u64 {
        let prefix = format!("ferroan_limit_hits_total{{limit=\"{limit}\",action=\"{action}\"}} ");
        ferroan_diag::metrics()
            .lines()
            .find_map(|line| line.strip_prefix(&prefix)?.trim().parse().ok())
            .unwrap_or(0)
    }

    /// Q721's region half through the real `ExperiencePreferences` PUT and not
    /// through [`ExperienceCaps::set_experience_permissions`] alone: 377's
    /// `if (!allow)` **inside** 370's `if(updated)` is the whole of the block
    /// cause's fire, and neither conjunct had a test of its own — every other
    /// case in this file drives the write method, which carries neither guard.
    ///
    /// The service's two answers are the pin's own documents, byte for byte from
    /// `fixtures/experience/connector.json`'s `allow first` (`Success`) and
    /// `forget missing` (`Failure`): the `<result>` is what
    /// `UpdateExperiencePermissions` (99-110) reads, so a refused write here is
    /// a refusal the pin recorded and not a synthesised one.
    ///
    /// The mutations this reddens are the two guards: dropping `!allowed` makes
    /// an allow post a revoke, and dropping `updated` makes a refused write post
    /// one. The two startup installs the hop needs are witnessed by
    /// `stage_workers_installs_the_two_frame_seams_q721_binds` in
    /// `crates/ferroan-region/src/startup.rs`, which is where a shipped region
    /// gets a `RevokeScene` at all.
    #[tokio::test]
    async fn the_block_cause_posts_only_for_a_block_the_service_stored() {
        let agent =
            Uuid::parse_str("11111111-1111-4111-8111-111111111111").expect("the capture's agent");
        let blocked =
            Uuid::parse_str("77777777-7777-4777-8777-777777777777").expect("a recorded id");
        let allowed =
            Uuid::parse_str("66666666-6666-4666-8666-666666666666").expect("a recorded id");

        let (stub, port, task) = RevokeStub::spawn(STORED.as_bytes()).await;
        let config = Config::parse(&format!(
            "[Modules]\nExperienceServices = RemoteExperienceServicesConnector\n\
             [ExperienceService]\nExperienceServerURI = http://127.0.0.1:{port}\n"
        ))
        .expect("the config parses");
        let client = ExperienceClient::open(&config)
            .await
            .expect("the remote connector opens");
        assert!(client.enabled(), "the handler gates on it before the post");
        let caps = Arc::new(ExperienceCaps::new(client, GroupsClient::default()));
        let recorder = Arc::new(RecordingRevoke::default());
        caps.bind_revoke_scene(recorder.clone());

        // An allow the service stored posts nothing: 377's `!allow` is false, so
        // the hop is not reached whatever the write answered.
        let answer = put(&caps, agent, allowed, "Allow").await;
        assert_eq!(answer.status.as_u16(), 200, "the allow answered");
        assert!(
            recorder.take().is_empty(),
            "an allow posted a revoke, so the guard is `!allowed` and not the write"
        );

        // A block the service stored posts once, naming the agent and the
        // Experience the body blocked: 382's `UpdateScriptExperiencePerms`.
        let answer = put(&caps, agent, blocked, "Block").await;
        assert_eq!(answer.status.as_u16(), 200, "the block answered");
        assert_eq!(
            recorder.take(),
            vec![(agent, blocked)],
            "382's hop did not name the agent and the Experience the body blocked"
        );

        // A block the service refused posts nothing: 370's `if(updated)` is
        // false, 377 is never reached, and the cache keeps the row it had —
        // `set_permissions` writes only on the `true` (429-431). The viewer is
        // still answered the shape its body asked for (259-263), which is the
        // 200 asserted here.
        stub.set_reply(REFUSED.as_bytes());
        let answer = put(&caps, agent, blocked, "Block").await;
        assert_eq!(
            answer.status.as_u16(),
            200,
            "a refused write still answers the shape the body asked for"
        );
        assert!(
            recorder.take().is_empty(),
            "a refused write posted a revoke, so the guard is 370's `updated`"
        );
        task.abort();
    }

    /// The unbound chain: a block the service stored, with no `RevokeScene`
    /// installed, must store, answer its 200 and panic at nothing. This is the
    /// shape a region whose startup did not install one runs, and the other
    /// case's refused write does **not** reach it — a folded failure answers
    /// `false` and 377 is never entered, so the same guard is exercised twice.
    /// Here the write is stored, 377 is entered, and only `post_block_revoke`'s
    /// `None` arm stands between that and a panic.
    #[tokio::test]
    async fn an_unbound_revoke_scene_lets_a_stored_block_answer_without_panicking() {
        // The reply never changes here, so the stub is held only for its port
        // and its task; the other case moves the reply mid-test.
        let (_stub, port, task) = RevokeStub::spawn(STORED.as_bytes()).await;
        let config = Config::parse(&format!(
            "[Modules]\nExperienceServices = RemoteExperienceServicesConnector\n\
             [ExperienceService]\nExperienceServerURI = http://127.0.0.1:{port}\n"
        ))
        .expect("the config parses");
        let client = ExperienceClient::open(&config)
            .await
            .expect("the remote connector opens");
        let caps = Arc::new(ExperienceCaps::new(client, GroupsClient::default()));
        // No `bind_revoke_scene`: the handle stays `None`.
        let agent = Uuid::parse_str("11111111-1111-4111-8111-111111111111").expect("an agent");
        let experience = Uuid::parse_str("77777777-7777-4777-8777-777777777777").expect("an id");
        let answer = (caps.service())(CapExchange {
            name: EXPERIENCE_PREFERENCES.to_owned(),
            path: format!("/caps/{EXPERIENCE_PREFERENCES}"),
            method: "PUT".to_owned(),
            query: String::new(),
            range: None,
            body: format!(
                "<llsd><map><key>{experience}</key><map><key>permission</key>\
                 <string>Block</string></map></map></llsd>"
            )
            .into_bytes(),
            agent_id: agent,
            peer: None,
        })
        .await;
        assert!(answer.handled, "the handler did not answer");
        assert_eq!(
            answer.status.as_u16(),
            200,
            "a block the service stored answers its 200 with no scene bound"
        );
        // The cache is the state the viewer asked to store, and it is written
        // before the hop (372-375), so the refusal to post leaves it standing.
        assert_eq!(
            caps.blocked_experiences(agent),
            vec![experience],
            "the refused post left the cache's own row behind"
        );
        task.abort();
    }

    /// Q721's review FIX 2: the walk's third outcome is the pin's throw, and the
    /// viewer is answered the pin's 500 for it.
    ///
    /// `ExperienceModule.cs` 658 at Pin10 asks the land channel for the parcel
    /// under `avatar.AbsolutePosition` and 662 dereferences `land.LandData` with
    /// no null test, so a block whose avatar stands where the land map holds no
    /// parcel throws a `NullReferenceException`. Nothing inside the module catches
    /// it: it leaves `SetExperiencePermissions` at 382 — past the service write at
    /// 368 and the cache write at 372-375 — and reaches
    /// `SimpleStreamHandler.Handle`'s catch (98-101), which sets the 500 and writes
    /// no body.
    ///
    /// The other two outcomes are not throws and answer the state document
    /// 259-263 builds. `NoPresence` is 380's `TryGetScenePresence` answering
    /// false, an avatar that has gone between the service write and the walk; the
    /// walk read nothing and changed nothing, and the viewer is owed the shape its
    /// body asked for either way.
    ///
    /// The mutation this reddens is the `matches!(walked, Some(RevokeWalk::NoLand))`
    /// arm: dropping it answers the 200 for a walk the pin threw on, and every
    /// other case in this file stays green because none of them drives the third
    /// outcome.
    #[tokio::test]
    async fn a_walk_that_finds_no_land_answers_the_five_hundred_the_pin_s_catch_sets() {
        let (_stub, port, task) = RevokeStub::spawn(STORED.as_bytes()).await;
        let config = Config::parse(&format!(
            "[Modules]\nExperienceServices = RemoteExperienceServicesConnector\n\
             [ExperienceService]\nExperienceServerURI = http://127.0.0.1:{port}\n"
        ))
        .expect("the config parses");
        let client = ExperienceClient::open(&config)
            .await
            .expect("the remote connector opens");
        let caps = Arc::new(ExperienceCaps::new(client, GroupsClient::default()));
        let recorder = Arc::new(RecordingRevoke::default());
        caps.bind_revoke_scene(recorder.clone());

        let agent =
            Uuid::parse_str("11111111-1111-4111-8111-111111111111").expect("the capture's agent");
        let blocked =
            Uuid::parse_str("77777777-7777-4777-8777-777777777777").expect("a recorded id");

        // The two outcomes that are not the pin's throw, each answered the state
        // document the body asked for.
        for (walked, what) in [
            (RevokeWalk::Walked, "a walk that ran to 698"),
            (
                RevokeWalk::NoPresence,
                "a walk that found no presence at 658",
            ),
        ] {
            recorder.answer_with(walked);
            let answer = put(&caps, agent, blocked, "Block").await;
            assert_eq!(
                answer.status.as_u16(),
                200,
                "{what} is not a throw, so the handler answered the state document"
            );
            assert!(
                !answer.body.is_empty(),
                "{what} answered a 200 with no body, and 259-263's document is the \
                 block the body asked for"
            );
        }

        // The throw.
        recorder.answer_with(RevokeWalk::NoLand);
        let answer = put(&caps, agent, blocked, "Block").await;
        assert_eq!(
            answer.status.as_u16(),
            500,
            "662's NullReferenceException reaches SimpleStreamHandler.Handle's catch \
             (98-101), which sets the 500"
        );
        assert!(
            answer.body.is_empty(),
            "the pin's catch writes no body, and a caps reply here would be a document \
             the pin never sent"
        );
        // The cache write at 372-375 precedes 382, so the stored block stands
        // through the throw exactly as it stands in the pin, and the avatar's next
        // cause re-derives 666's intersection from it.
        assert_eq!(
            caps.blocked_experiences(agent),
            vec![blocked],
            "the 500 left the cache's own row behind, as 372-375 put it there before 382"
        );
        // And the hop fired for all three, which is what makes the difference
        // between them the walk's answer and not a second guard at 377.
        assert_eq!(
            recorder.take(),
            vec![(agent, blocked); 3],
            "every stored block posted the hop, so the 500 is the walk's answer and \
             not another guard"
        );
        task.abort();
    }

    /// The block cause's hop that does not answer until the case lets it
    /// (Q721's review FIX 4). The bound counts places held *while* a walk runs,
    /// and [`RecordingRevoke`] answers at once, so it gives the place straight
    /// back and no case can fill them.
    struct HoldingRevoke {
        posts: std::sync::Mutex<Vec<(Uuid, Uuid)>>,
        /// One sender per held post, pushed **before** the post is recorded, so a
        /// reader that sees `n` posts also sees `n` senders and can release them.
        gates: std::sync::Mutex<Vec<tokio::sync::oneshot::Sender<()>>>,
        /// The places the *queue* holds (Q721's review FIX B), one per post and in
        /// post order. The double moves each reservation out of the future it was
        /// handed and into here, which is the shape of the frame's own queue: the
        /// `Request` that carries the reservation outlives the CAPS handler that
        /// posted it, so a transport that cancels that handler does not give the
        /// place back while the whole-region scan is still waiting its turn.
        /// [`Self::release_all`] is the frame running those scans to the end.
        queued: std::sync::Mutex<Vec<Reservation>>,
    }

    impl HoldingRevoke {
        /// How many walks reached the hop over the whole case. `posts` is never
        /// cleared — `release_all` takes the **gates** and the queue and leaves the
        /// record — so the figure counts an admitted walk twice over only in the
        /// sense that matters here: sixteen held walks read sixteen, and one more
        /// admitted walk reads seventeen. A place still spent refuses that
        /// seventeenth before it writes to the service, and the figure stays at
        /// sixteen.
        fn held(&self) -> usize {
            self.posts.lock().unwrap().len()
        }

        /// How many places the queue still holds: the region's own count of
        /// outstanding walks, read from the far side of the hop.
        fn places(&self) -> usize {
            self.queued.lock().unwrap().len()
        }

        /// Let every held post reach the end. The gates open first and the queue's
        /// places are given back after, which is the dispatch arm's order — the
        /// answer is sent and the reservation dropped — and not the reverse. The
        /// count returned is the places given back.
        ///
        /// A send to a dropped receiver means the case cancelled that walk's
        /// future, which `a_block_whose_handler_was_dropped_still_holds_its_place_
        /// until_the_frame_runs_the_walk` does on purpose. That cancellation costs
        /// nothing here: the place left the future when the request was posted, so
        /// the count is the full sixteen whether every handler is waiting or none
        /// is, and the shortfall the old shape returned is the witness that shape
        /// gave the place back too early.
        fn release_all(&self) -> usize {
            let gates = std::mem::take(&mut *self.gates.lock().unwrap());
            // `send` takes the sender by value, so the sends are collected into a
            // `Vec` that owns each one and then run.
            for gate in gates {
                let _ = gate.send(());
            }
            let queued = std::mem::take(&mut *self.queued.lock().unwrap());
            let given_back = queued.len();
            // `Vec`'s own drop runs every element's `Drop`, which is the give-back.
            drop(queued);
            given_back
        }
    }

    impl RevokeScene for HoldingRevoke {
        fn experience_revoke(
            &self,
            agent: Uuid,
            experience: Uuid,
            reservation: Reservation,
        ) -> Pin<Box<dyn Future<Output = Result<RevokeWalk, TerrainError>> + Send + '_>> {
            let (gate, held) = tokio::sync::oneshot::channel();
            // The place leaves this future here (Q721's review FIX B) and is pushed
            // **before** the post is recorded, so a reader that sees `n` posts also
            // sees `n` places and `n` gates.
            self.queued.lock().unwrap().push(reservation);
            self.gates.lock().unwrap().push(gate);
            self.posts.lock().unwrap().push((agent, experience));
            Box::pin(async move {
                let _ = held.await;
                Ok(RevokeWalk::Walked)
            })
        }
    }

    /// How long a case waits for a block to reach the hop, for a held walk to
    /// answer its gate, and for the seventeenth to be refused instead of queueing
    /// behind one. Thirty seconds is `changed_flags.rs`'s own figure for a section
    /// whose remaining work is parked; nothing here parks, and the wait is a bound
    /// and not an expectation.
    const HOLD_WAIT: std::time::Duration = std::time::Duration::from_secs(30);

    /// The two ceiling cases read the process-global refusal counter for
    /// [`ferroan_diag::REGION_EXPERIENCE_REVOKE_INFLIGHT`] and must not
    /// interleave: one fills the bound on purpose and asserts the refusal it
    /// caused, and the other asserts that no refusal happened while its own
    /// blocks were admitted. Read through [`ferroan_diag::metrics`] the counter
    /// belongs to the whole test binary, so a case that takes the lock and one
    /// that does not race, and the one that does not take it fails with a count
    /// of one refusal it never produced. `give_drive.rs`'s `WALK_METRICS` is the
    /// same shape of lock over the same kind of counter.
    static INFLIGHT_METRICS: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

    /// Q721's review FIX 4: the bound, its refusal, and the place given back.
    ///
    /// [`MAX_EXPERIENCE_REVOKE_INFLIGHT`] is 16, the figure
    /// `MAX_ESTATE_EXPERIENCE_INFLIGHT` gives for requests the frame has not
    /// answered, and a unit here is heavier: a block walk is a whole-region scan of
    /// every live root and every item under it (`ExperienceModule.cs` 668's
    /// `ForEachSOG` at Pin10), not one viewer packet.
    ///
    /// The place is taken **before** the block is stored (Q721's review FIX A) and
    /// given back only when the walk has run. That order is the whole of the fix:
    /// the pin finishes its walk at `ExperienceModule.cs` 382 before returning at
    /// 386, so a viewer told its block was stored has been told the truth only
    /// because the scan already happened. The reason FIX A first gave for that
    /// order was wider and was wrong: that 382 is the only call reaching the
    /// ordinary-mask branch, so a block stored without its walk survives every
    /// later parcel entry too. 675's mask test carries no `via_agent` — it gates
    /// only the `else if` at 682 — and 664 reads the cache 375 wrote, so a stored
    /// block does drop the Experience out of 666's `allowed` and 677 does end the
    /// grant on the next walk. What is left is the order and not the permanence:
    /// 382 runs before 386 answers, and a recovery that waits on a parcel entry
    /// waits on movement, `TriggerAvatarEnteringNewParcel` having one caller,
    /// `LandManagementModule.cs` 550, raised only when the land under the avatar
    /// changes. Refusing before the write means the seventeenth viewer is told
    /// "not now" and the region holds no block it cannot walk.
    ///
    /// The three things this witnesses, in order: sixteen outstanding walks fill
    /// it; the seventeenth block is refused with a 503 and **no service write** —
    /// never reaching the frame, and reported through `ferroan_diag::refuse` under
    /// [`ferroan_diag::REGION_EXPERIENCE_REVOKE_INFLIGHT`]; and the sixteen walks
    /// give their places back, so the next block is admitted.
    ///
    /// The mutation this reddens is [`Reservation`]'s `Drop` with its body emptied:
    /// the place is then given back on no path at all, the outstanding count drifts
    /// upward on every block a region serves, the block behind the sixteen answers
    /// is refused instead of admitted so `held()` stays at sixteen and the wait runs
    /// out, and after sixteen blocks the region stops revoking anything at all. The
    /// case beside it,
    /// `a_block_whose_handler_was_dropped_still_holds_its_place_until_the_frame_runs_the_walk`,
    /// names the one path a return cannot cover — a cancelled handler whose request
    /// is already queued — and is reddened by the mutation that puts the place back
    /// in the future instead of the request (Q721's review FIX B).
    #[tokio::test]
    async fn the_sixteenth_outstanding_walk_fills_the_bound_and_the_answer_gives_the_place_back() {
        let _guard = INFLIGHT_METRICS.lock().await;
        let (stub, port, task) = RevokeStub::spawn(STORED.as_bytes()).await;
        let config = Config::parse(&format!(
            "[Modules]\nExperienceServices = RemoteExperienceServicesConnector\n\
             [ExperienceService]\nExperienceServerURI = http://127.0.0.1:{port}\n"
        ))
        .expect("the config parses");
        let client = ExperienceClient::open(&config)
            .await
            .expect("the remote connector opens");
        let caps = Arc::new(ExperienceCaps::new(client, GroupsClient::default()));
        let holder = Arc::new(HoldingRevoke {
            posts: std::sync::Mutex::new(Vec::new()),
            gates: std::sync::Mutex::new(Vec::new()),
            queued: std::sync::Mutex::new(Vec::new()),
        });
        caps.bind_revoke_scene(holder.clone());

        let agent =
            Uuid::parse_str("11111111-1111-4111-8111-111111111111").expect("the capture's agent");
        let refused_experience = Uuid::from_u128(0x7210_0300);
        let admitted_experience = Uuid::from_u128(0x7210_0400);
        let before = limit_hits(ferroan_diag::REGION_EXPERIENCE_REVOKE_INFLIGHT, "refuse");

        // Sixteen blocks, none answered. Each is its own task, because a held walk
        // does not answer and the seventeenth must be sent while all sixteen are
        // still held.
        let mut held = Vec::new();
        for index in 0..MAX_EXPERIENCE_REVOKE_INFLIGHT {
            let caps = Arc::clone(&caps);
            let experience = Uuid::from_u128(0x7210_0200 + index as u128);
            held.push(tokio::spawn(async move {
                put(&caps, agent, experience, "Block").await
            }));
        }

        // The sixteen reach the hop one service round trip at a time — 368's write
        // precedes 382's post — so the fill is waited for and not assumed.
        let deadline = std::time::Instant::now() + HOLD_WAIT;
        while holder.held() < MAX_EXPERIENCE_REVOKE_INFLIGHT && std::time::Instant::now() < deadline
        {
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        assert_eq!(
            holder.held(),
            MAX_EXPERIENCE_REVOKE_INFLIGHT,
            "only {} of the {} blocks reached the hop within the wait",
            holder.held(),
            MAX_EXPERIENCE_REVOKE_INFLIGHT
        );

        // FIX A's witness is a count of service writes, so the fill is read here
        // and not before the spawn loop: the sixteen admitted blocks each wrote
        // once, and the figure the seventeenth must leave alone is sixteen.
        let writes_after_fill = stub.writes();
        assert_eq!(
            writes_after_fill, MAX_EXPERIENCE_REVOKE_INFLIGHT,
            "the sixteen admitted blocks did not each reach the service, so the \
             figure below does not count what this case sent"
        );

        // The seventeenth. It must answer rather than wait on a held walk, which
        // is what makes the refusal a refusal and not a queue.
        let refused =
            tokio::time::timeout(HOLD_WAIT, put(&caps, agent, refused_experience, "Block"))
                .await
                .expect("the seventeenth block waited on a held walk instead of meeting the bound");
        assert_eq!(
            refused.status.as_u16(),
            503,
            "the refusal is not one of the four ways a walk does not run (Q721's \
             review FIX A). Those four answer *after* the block was stored at 369, \
             and a seventeenth stored against a full bound would leave its grant \
             standing until the avatar moves: 675's mask test carries no `via_agent`, \
             so the next parcel entry does clear it, but that entry has one caller \
             and is raised only on movement, while the pin at 382 never answers \
             before its walk. The bound is met before the write, so this answer is \
             Ferroan's own and not the state document the pin's queue never needs"
        );
        assert_eq!(
            refused.body,
            Vec::<u8>::new(),
            "the 503 carries no body, as no answer this caps chain sends does"
        );
        assert_eq!(
            stub.writes(),
            writes_after_fill,
            "the refused block was stored anyway, so the place is reserved after \
             369's write and not before it (Q721's review FIX A)"
        );
        assert_eq!(
            holder.held(),
            MAX_EXPERIENCE_REVOKE_INFLIGHT,
            "the refused block reached the hop, so the bound is taken after the \
             post and not before it"
        );
        assert_eq!(
            holder.places(),
            MAX_EXPERIENCE_REVOKE_INFLIGHT,
            "the refused block spent a place and gave it straight back, so the \
             queue holds more than the region's own count of outstanding walks"
        );
        assert_eq!(
            limit_hits(ferroan_diag::REGION_EXPERIENCE_REVOKE_INFLIGHT, "refuse"),
            before + 1,
            "the refusal left no readout under the limit id its row names"
        );

        // The sixteen answers, and then the places back.
        assert_eq!(
            holder.release_all(),
            MAX_EXPERIENCE_REVOKE_INFLIGHT,
            "a held walk had no place left in the queue to give back"
        );
        for (index, handle) in held.into_iter().enumerate() {
            let answer = handle.await.expect("a held walk's PUT panicked");
            assert_eq!(
                answer.status.as_u16(),
                200,
                "held walk {index} answered {}",
                answer.status
            );
        }

        // The place is given back, so the next block is **admitted** rather than
        // refused. The admission is observed by spawning the PUT and watching the
        // holder take it, and not by awaiting it: the walk it reaches is held by
        // the same gate as the sixteen before it, nothing in this case releases
        // that gate, and an await on it would wait for a release that is never
        // coming. Reaching the holder at all is the witness — a place still spent
        // would refuse the PUT before it posted, the holder would stay at sixteen,
        // and the wait below would run out and fail.
        let admitted = tokio::spawn({
            let caps = Arc::clone(&caps);
            async move { put(&caps, agent, admitted_experience, "Block").await }
        });
        let deadline = std::time::Instant::now() + HOLD_WAIT;
        while holder.held() < MAX_EXPERIENCE_REVOKE_INFLIGHT + 1
            && std::time::Instant::now() < deadline
        {
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        assert_eq!(
            holder.held(),
            MAX_EXPERIENCE_REVOKE_INFLIGHT + 1,
            "a walk that answered gave its place back, so the next block was admitted \
             rather than refused"
        );
        assert_eq!(
            limit_hits(ferroan_diag::REGION_EXPERIENCE_REVOKE_INFLIGHT, "refuse"),
            before + 1,
            "the admitted block was refused too, so the place was not given back"
        );

        // Let the admitted walk answer, so nothing is outstanding when the test
        // ends and a case that leaves one cannot pass by finishing first.
        assert_eq!(
            holder.release_all(),
            1,
            "the admitted walk reached the hop and had no gate to release it"
        );
        let admitted = tokio::time::timeout(HOLD_WAIT, admitted)
            .await
            .expect("the admitted block never answered")
            .expect("the admitted block's PUT panicked");
        assert_eq!(
            admitted.status.as_u16(),
            200,
            "the block past the bound answered {}",
            admitted.status
        );
        task.abort();
    }

    /// Q721's review FIX B: the place belongs to the queued request and not to the
    /// handler that posted it.
    ///
    /// A CAPS handler is a future the transport can drop — a viewer that gives up
    /// waiting for the reply, or a shutdown that cancels the connection task. The
    /// request it posted has already left on the frame's channel, which is
    /// unbounded (`scene_open.rs` 297 at Pin10's own shape), and the frame runs the
    /// walk whether or not the answer still has a receiver. A guard that lived in
    /// the handler therefore gave the place back **before** the whole-region scan
    /// it was counting had run, and sixteen cancellations against a busy frame
    /// queued more than sixteen scans while the bound read empty.
    ///
    /// The reservation now rides the frame's request and the dispatch arm drops it
    /// after the walk and after the answer, so this case drops a handler and
    /// watches the count stay full: the dropped block's place is still spent, the
    /// seventeenth is refused with a 503 and no service write, and only once the
    /// frame has run the walks does the next block get in.
    ///
    /// The mutation this reddens is putting the reservation back in the handler's
    /// future, which is where the old `RevokePlace` guard lived: the cancelled
    /// walk's place is then given back by the cancellation, the count reads
    /// fifteen where sixteen are outstanding, the seventeenth is admitted and
    /// posts, so `held()` reaches seventeen, `stub.writes()` reaches seventeen and
    /// the refusal readout below never appears. The sibling case is reddened by
    /// the opposite mutation — [`Reservation`]'s `Drop` with its body emptied — and
    /// the two together are what pin the place to the walk and not to either end.
    #[tokio::test]
    async fn a_block_whose_handler_was_dropped_still_holds_its_place_until_the_frame_runs_the_walk()
    {
        let _guard = INFLIGHT_METRICS.lock().await;
        let (stub, port, task) = RevokeStub::spawn(STORED.as_bytes()).await;
        let config = Config::parse(&format!(
            "[Modules]\nExperienceServices = RemoteExperienceServicesConnector\n\
             [ExperienceService]\nExperienceServerURI = http://127.0.0.1:{port}\n"
        ))
        .expect("the config parses");
        let client = ExperienceClient::open(&config)
            .await
            .expect("the remote connector opens");
        let caps = Arc::new(ExperienceCaps::new(client, GroupsClient::default()));
        let holder = Arc::new(HoldingRevoke {
            posts: std::sync::Mutex::new(Vec::new()),
            gates: std::sync::Mutex::new(Vec::new()),
            queued: std::sync::Mutex::new(Vec::new()),
        });
        caps.bind_revoke_scene(holder.clone());

        let agent =
            Uuid::parse_str("11111111-1111-4111-8111-111111111111").expect("the capture's agent");
        let dropped_experience = Uuid::from_u128(0x7210_0500);
        let refused_experience = Uuid::from_u128(0x7210_0800);
        let admitted_experience = Uuid::from_u128(0x7210_0600);
        let before = limit_hits(ferroan_diag::REGION_EXPERIENCE_REVOKE_INFLIGHT, "refuse");
        // Fifteen, so the walk whose handler is dropped is the sixteenth and the
        // count reads full at the moment of the drop rather than before it.
        let held_count = MAX_EXPERIENCE_REVOKE_INFLIGHT - 1;

        let mut held = Vec::new();
        for index in 0..held_count {
            let caps = Arc::clone(&caps);
            let experience = Uuid::from_u128(0x7210_0700 + index as u128);
            held.push(tokio::spawn(async move {
                put(&caps, agent, experience, "Block").await
            }));
        }
        let dropped = tokio::spawn({
            let caps = Arc::clone(&caps);
            async move { put(&caps, agent, dropped_experience, "Block").await }
        });

        // The sixteen reach the hop one service round trip at a time — 368's write
        // precedes 382's post — so the fill is waited for and not assumed.
        let deadline = std::time::Instant::now() + HOLD_WAIT;
        while holder.held() < MAX_EXPERIENCE_REVOKE_INFLIGHT && std::time::Instant::now() < deadline
        {
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        assert_eq!(
            holder.held(),
            MAX_EXPERIENCE_REVOKE_INFLIGHT,
            "only {} of the {} blocks reached the hop within the wait, so the bound was \
             not full when the handler was dropped",
            holder.held(),
            MAX_EXPERIENCE_REVOKE_INFLIGHT
        );
        // FIX A's witness read from the other side: the sixteen admitted blocks
        // each wrote once, and nothing after this point may write again until the
        // frame has run the walks.
        let writes_after_fill = stub.writes();
        assert_eq!(
            writes_after_fill, MAX_EXPERIENCE_REVOKE_INFLIGHT,
            "the sixteen admitted blocks did not each reach the service, so the \
             figure below does not count what this case sent"
        );

        // The drop, and the witness that it landed: the task is cancelled where it
        // is parked on the walk's gate, a cancelled task's join handle answers
        // `is_cancelled`, and the future tokio dropped carried the gate receiver
        // with it.
        dropped.abort();
        assert!(
            match dropped.await {
                Ok(answer) => panic!(
                    "the dropped block answered {} instead of being cancelled, so this case \
                     never exercised the path it names",
                    answer.status
                ),
                Err(error) => error.is_cancelled(),
            },
            "the dropped block's task ended some other way than cancellation"
        );

        // FIX B's witness, and the reason the drop is worth a case of its own: the
        // cancelled handler took its gate receiver with it, and its place did not
        // go with it. The request is on the frame's channel, the frame has not run
        // the walk, and the bound still reads full.
        assert_eq!(
            holder.places(),
            MAX_EXPERIENCE_REVOKE_INFLIGHT,
            "the dropped handler gave its place back, so the place still rides the \
             handler's future and not the request the frame has not run yet"
        );
        assert_eq!(
            holder.held(),
            MAX_EXPERIENCE_REVOKE_INFLIGHT,
            "the dropped walk never reached the hop, so this case cancelled a PUT \
             that had not posted and witnesses nothing"
        );

        // The seventeenth. Refused before the write, as the sibling case has it,
        // and not queued behind the sixteen whole-region scans the bound is
        // supposed to be counting.
        let refused =
            tokio::time::timeout(HOLD_WAIT, put(&caps, agent, refused_experience, "Block"))
                .await
                .expect(
                    "the block behind a dropped handler waited on a held walk instead of \
                     meeting the bound",
                );
        assert_eq!(
            refused.status.as_u16(),
            503,
            "a dropped handler freed a place, so sixteen cancellations against a \
             busy frame queue more than sixteen scans while the bound reads empty"
        );
        assert_eq!(
            stub.writes(),
            writes_after_fill,
            "the refused block was stored anyway, so the place is reserved after \
             369's write and not before it"
        );
        assert_eq!(
            holder.held(),
            MAX_EXPERIENCE_REVOKE_INFLIGHT,
            "the refused block posted, so a place was spent twice over for one walk"
        );
        assert_eq!(
            limit_hits(ferroan_diag::REGION_EXPERIENCE_REVOKE_INFLIGHT, "refuse"),
            before + 1,
            "the refusal left no readout under the limit id its row names"
        );

        // The frame runs the sixteen walks it has queued, the dropped handler's
        // among them, and each place goes back with the walk that earned it.
        assert_eq!(
            holder.release_all(),
            MAX_EXPERIENCE_REVOKE_INFLIGHT,
            "the queue held no place for one of the posts, so the frame has a walk \
             to run for sixteen and a place to give back for fifteen"
        );
        for (index, handle) in held.into_iter().enumerate() {
            let answer = handle.await.expect("a held walk's PUT panicked");
            assert_eq!(
                answer.status.as_u16(),
                200,
                "held walk {index} answered {}",
                answer.status
            );
        }
        assert_eq!(
            holder.places(),
            0,
            "a walk the frame ran still holds its place"
        );

        // And only now is the next block admitted, which is the whole of what the
        // old shape got wrong in the other direction: a place spent by a walk that
        // never ran is a place the next viewer's block waits for forever.
        let admitted = tokio::spawn({
            let caps = Arc::clone(&caps);
            async move { put(&caps, agent, admitted_experience, "Block").await }
        });
        let deadline = std::time::Instant::now() + HOLD_WAIT;
        while holder.held() < MAX_EXPERIENCE_REVOKE_INFLIGHT + 1
            && std::time::Instant::now() < deadline
        {
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        assert_eq!(
            holder.held(),
            MAX_EXPERIENCE_REVOKE_INFLIGHT + 1,
            "the block behind the drained queue was still refused, so the places the \
             frame gave back did not reach the bound"
        );
        assert_eq!(
            limit_hits(ferroan_diag::REGION_EXPERIENCE_REVOKE_INFLIGHT, "refuse"),
            before + 1,
            "the admitted block was refused too, so the frame's give-back did not \
             reach the bound"
        );
        assert_eq!(
            holder.release_all(),
            1,
            "the admitted walk reached the hop and the queue held no place for it"
        );
        let admitted = tokio::time::timeout(HOLD_WAIT, admitted)
            .await
            .expect("the admitted block never answered")
            .expect("the admitted block's PUT panicked");
        assert_eq!(
            admitted.status.as_u16(),
            200,
            "the block behind a dropped handler answered {}",
            admitted.status
        );
        task.abort();
    }

    // ---- the Q669 capture ----

    /// The token a Q669 row records where the pin's `UUID.Random()` (293) put
    /// the id it created, in a form, a reply, an owned list or an answer.
    const CREATED_TOKEN: &str = "{created_public_id}";

    /// The two halves of a recorded form around [`CREATED_TOKEN`], or `None`
    /// for a form that carries no token.
    fn split_token(form: &str) -> Option<(&str, &str)> {
        let at = form.find(CREATED_TOKEN)?;
        Some((&form[..at], &form[at + CREATED_TOKEN.len()..]))
    }

    /// A recorded reply with the token in the id this row's client posted.
    fn substitute_generated(reply: &[u8], generated: &Option<Uuid>) -> Vec<u8> {
        match generated {
            Some(id) => String::from_utf8_lossy(reply)
                .replace(CREATED_TOKEN, &id.to_string())
                .into_bytes(),
            None => reply.to_vec(),
        }
    }

    /// The same tokenisation over a form or an answer this side produced, so the
    /// two sides of a comparison carry the token and not the run's own value.
    fn tokenise_generated(text: &str, generated: &Option<Uuid>) -> String {
        match generated {
            Some(id) => text.replace(&id.to_string(), CREATED_TOKEN),
            None => text.to_owned(),
        }
    }

    /// `fixtures/experience/write.json`: the four write caps' recorded answers,
    /// written by `cargo xtask experience write-generate` from
    /// `tools/experience-caps-oracle`. The two `RegisterSimpleHandler` names are
    /// recorded from the `SimpleStreamHandler` the pin's own `RegisterCaps`
    /// registered, whose catch answers the 500; the two POST handlers are served
    /// over a loopback `BaseHttpServer` and posted to over HTTP, because
    /// `BaseStreamHandler.Handle` 54-76 catches nothing and the 500 of a throw
    /// is `BaseHttpServer`'s own (870-880). Nothing here is re-encoded by this
    /// crate: the bytes are the handlers', the service halves are the pin's
    /// connector's forms and the pin's served post handler's replies.
    fn write_fixture() -> Value {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/experience/write.json"
        );
        let fixture: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        assert_eq!(
            fixture["pin"],
            ferroan_http::REFERENCE_TRANQUILLITY_REVISION
        );
        assert_eq!(
            fixture["backend"],
            serde_json::json!("in-process-and-loopback")
        );
        fixture
    }

    /// The path a write replay's exchanges carry. The registered path is
    /// `UUID.Random()` per run, so the rows whose query carries it record the
    /// `{registered_path}` token and the replay substitutes this; the handler's
    /// split counts on the token's occurrences exactly as the pin's does on its
    /// own.
    const WRITE_REPLAY_PATH: &str = "/caps/00000000-0000-4000-8000-000000000669";

    /// The object and item ids a `GetMetadata` replay sends. The pin's run placed
    /// a part and an item whose ids are `UUID.Random()` per run and recorded the
    /// request as the `{object_id}` and `{item_id}` tokens, and the scene read is
    /// stood in for by the row's own placement, so what the replay compares is
    /// the handler's answer for whatever the stand-in answers and these two ids
    /// are only what it is asked about. The production binding answers from a
    /// real frame and is witnessed over one by
    /// `the_bound_frame_scene_answers_what_the_scene_holds`.
    const WRITE_REPLAY_OBJECT: &str = "00000000-0000-4000-8000-00000000000a";
    const WRITE_REPLAY_ITEM: &str = "00000000-0000-4000-8000-00000000000b";

    /// The gate a write replay binds: the region's estate identities from a
    /// config whose estate owner is `owner`, which is the arm
    /// `CanAcquireExperience` 348-349's `CanIssueEstateCommand` reads through
    /// `Scene.Permissions` 867-879. `owner` itself is estate staff and nobody
    /// else is, so the same gate answers the permitting and the refusing rows.
    fn write_gate(owner: Uuid) -> StaffGate {
        let base = "http://127.0.0.1:9000";
        let server = Config::parse(&format!(
            "[Network]\nbind_ip_address=127.0.0.1\nhttp_listener_port=9000\n\
             [GridService]\nGridServerURI={base}\n[PresenceService]\nPresenceServerURI={base}\n\
             [GridUserService]\nGridUserServerURI={base}\n[Map]\nGenerateMaptiles=false\n\
             [Estates]\nDefaultEstateOwnerUUID={owner}\n"
        ))
        .unwrap();
        let regions = Config::parse(
            "[Fixture Region]\nRegionUUID=00000000-0000-0000-0000-000000000007\n\
             Location=1000,1000\nInternalAddress=127.0.0.1\nInternalPort=9000\n\
             ExternalHostName=127.0.0.1\n",
        )
        .unwrap();
        StaffGate::from_config(
            &crate::config::RegionConfig::from_configs(&server, &regions).unwrap(),
        )
    }

    /// A gate over the estate owner `owner`, with the two `[Permissions]` keys
    /// the god path reads. `region_owner_is_god` makes the estate owner a god;
    /// `serverside_object_permissions = false` puts the gate in bypass, where
    /// [`StaffGate::can_issue_estate_command`] answers true for every non-nil
    /// agent while [`StaffGate::is_administrator`] answers false for every one
    /// but a god. That pair is what tells the two arms of
    /// `CanAcquireExperience`'s switch apart: under enforcement both answer yes
    /// for the estate owner and no for a stranger, so no agent separates them
    /// there.
    fn acquire_gate(owner: Uuid, region_owner_is_god: bool, bypass: bool) -> StaffGate {
        let base = "http://127.0.0.1:9000";
        let mut text = format!(
            "[Network]\nbind_ip_address=127.0.0.1\nhttp_listener_port=9000\n\
             [GridService]\nGridServerURI={base}\n\
             [PresenceService]\nPresenceServerURI={base}\n\
             [GridUserService]\nGridUserServerURI={base}\n\
             [Map]\nGenerateMaptiles=false\n\
             [Estates]\nDefaultEstateOwnerUUID={owner}\n\
             [Permissions]\nregion_owner_is_god={region_owner_is_god}\n"
        );
        if bypass {
            text.push_str("serverside_object_permissions=false\n");
        }
        let server = Config::parse(&text).unwrap();
        let regions = Config::parse(
            "[Fixture Region]\nRegionUUID=00000000-0000-0000-0000-000000000007\n\
             Location=1000,1000\nInternalAddress=127.0.0.1\nInternalPort=9000\n\
             ExternalHostName=127.0.0.1\n",
        )
        .unwrap();
        StaffGate::from_config(
            &crate::config::RegionConfig::from_configs(&server, &regions).unwrap(),
        )
    }

    /// The acquire context over one policy string and one gate. An empty policy
    /// is the key absent, which `Initialise` 61 answers with its own default.
    fn acquire_with(policy: &str, gate: StaffGate) -> AcquireContext {
        let text = if policy.is_empty() {
            "[Experience]\n".to_owned()
        } else {
            format!("[Experience]\nExperienceCreators={policy}\n")
        };
        AcquireContext::new(&Config::parse(&text).unwrap(), gate)
    }

    /// `CanAcquireExperience` 342–351's switch, asked directly. This is the
    /// only place its three arms are told apart: the replay's estate-owner gate
    /// answers no agent's god path, so the one row that reaches
    /// `"AdminsOnly" => self.gate.is_administrator(agent)` answering true sits
    /// on `WRITE_NOT_REPLAYED`, and without this test that arm ships
    /// unexercised while the capture records it.
    ///
    /// The arms part on the gate's answer and not on the agent, which is why
    /// the test carries two gates. Under enforcement with the estate owner a
    /// god, the `AdminsOnly` arm and the default arm both answer yes for the
    /// owner and no for a stranger and for the nil agent, so no agent there
    /// separates them; `Anyone` is told apart by the nil agent alone. Under
    /// bypass the default arm answers yes for every non-nil agent while the
    /// `AdminsOnly` arm answers no for every one but a god, so the two part on
    /// an agent that is neither.
    #[test]
    fn the_acquire_policy_switch_answers_the_three_policies() {
        let owner = Uuid::from_u128(0x669);
        let stranger = Uuid::from_u128(0x668);

        // Enforcement, the estate owner a god.
        let enforcing = acquire_gate(owner, true, false);
        assert!(
            enforcing.is_administrator(owner),
            "the gate stopped answering the owner's god path, so the arm below \
                 is not the one under test"
        );
        assert!(!enforcing.is_administrator(stranger));
        assert!(enforcing.can_issue_estate_command(owner));
        assert!(!enforcing.can_issue_estate_command(stranger));
        for policy in [
            "",
            "EstateManagersAndRegionOwners",
            "AdminsOnly",
            // A policy string the switch does not name takes the default arm,
            // which is what `Initialise` 61's own default produces.
            "nonsense",
        ] {
            let context = acquire_with(policy, enforcing.clone());
            assert!(context.permits(owner), "{policy:?}: the owner is permitted");
            assert!(
                !context.permits(stranger),
                "{policy:?}: a stranger is not permitted"
            );
            assert!(
                !context.permits(Uuid::nil()),
                "{policy:?}: the nil agent is not permitted"
            );
        }
        assert!(
            acquire_with("Anyone", enforcing).permits(Uuid::nil()),
            "Anyone answers yes for the nil agent, which no other arm does"
        );

        // Bypass: the two arms part on an agent that is neither owner nor god.
        let bypassing = acquire_gate(stranger, false, true);
        assert!(
            bypassing.can_issue_estate_command(stranger),
            "bypass answers the estate command for every non-nil agent"
        );
        assert!(
            !bypassing.is_administrator(stranger),
            "bypass is not a god path, so the AdminsOnly arm below is not the \
                 one under test"
        );
        assert!(
            !acquire_with("AdminsOnly", bypassing.clone()).permits(stranger),
            "AdminsOnly asks IsAdministrator, which bypass does not answer"
        );
        assert!(
            acquire_with("", bypassing).permits(stranger),
            "the default arm asks CanIssueEstateCommand, which bypass answers"
        );
    }

    /// The scene read `GetMetadataPostHandler` 996-1002 makes, stood in for by
    /// the row's own placement: the part and the item the pin's run placed, and
    /// the experience id that item carries.
    ///
    /// The read the region binds is [`FrameMetadataScene`], over a real frame;
    /// the fixture's placed ids are the pin's run's `UUID.Random()` ids and no
    /// frame holds them, so what this replay compares is the handler's use of
    /// the answer and not the answer itself. The binding itself is witnessed
    /// over a real frame by
    /// `the_bound_frame_scene_answers_what_the_scene_holds`.
    ///
    /// It answers the placed pair and [`MetadataItem::Missing`] for every other
    /// one, and it is built from the row's recorded `has_part` and
    /// `part_experience` and not from the recorded answer. Both halves matter. A
    /// stand-in built from the answer proves the handler formats what it was
    /// given and says nothing about what it asked for, so a handler that passed
    /// the nil id for both would still produce the recorded document; and one
    /// that answered the placed pair for any id proves nothing either. As it
    /// stands a handler that read the ids the request named gets the row's
    /// answer, and one that read any other — the nil the two absent keys coerce
    /// to, the unknown object, the unknown item, the integer the wrong-typed row
    /// sends — gets the undef, which is the pin's own answer for a part or an
    /// item the scene does not hold (1017) and what those four rows record.
    struct WriteMetadataScene {
        object: Uuid,
        item: Uuid,
        /// The experience id the placed item carries, or `None` when the row
        /// placed no part at all.
        carries: Option<Uuid>,
    }

    impl MetadataScene for WriteMetadataScene {
        fn item_experience(
            &self,
            object: Uuid,
            item: Uuid,
        ) -> Pin<Box<dyn Future<Output = MetadataItem> + Send + '_>> {
            let answer = match self.carries {
                Some(experience) if object == self.object && item == self.item => {
                    MetadataItem::Experience(experience)
                }
                _ => MetadataItem::Missing,
            };
            Box::pin(std::future::ready(answer))
        }
    }

    /// The FIX's behavioural witness (Q669's review round): the production
    /// binding — [`FrameMetadataScene`] over a real frame — driven through the
    /// cap's real path, the way the region's startup binds it. The three
    /// documents the pin writes (1007–1017) are compared as the capture's
    /// literals: a placed row answers its `ExperienceID`, a placed row whose
    /// id is the zero UUID answers the empty map, and every id the scene does
    /// not hold answers the undef — an unknown object, an unknown item, and
    /// the nil the two absent keys coerce to.
    ///
    /// The replay's stand-in cannot witness this read: the fixture's placed
    /// ids are the pin's run's `UUID.Random()` ids and no frame holds them, so
    /// the replay compares the handler's use of the answer and not the answer.
    /// What this test adds is the frame-thread read itself — a binding that
    /// answered `Missing` for every id, or asked with the wrong one of the
    /// two, or the region's startup leaving it unbound, goes red here or at
    /// the wiring test in the binary.
    #[tokio::test]
    async fn the_bound_frame_scene_answers_what_the_scene_holds() {
        use ferroan_scene::{ObjectGroup, blank_item, blank_part};

        let object = Uuid::from_u128(0x669_0001);
        let item = Uuid::from_u128(0x669_0002);
        let carried = Uuid::from_u128(0x666_0003);
        let bare = Uuid::from_u128(0x669_0004);
        let stranger = Uuid::from_u128(0x669_0005);

        let mut part = blank_part();
        part.uuid = object;
        let mut row = blank_item(0);
        row.item_id = item;
        row.experience_id = carried;
        part.items.push(row);
        let mut bare_row = blank_item(0);
        bare_row.item_id = bare;
        part.items.push(bare_row);
        let frame = Arc::new(
            TerrainFrame::with_objects(
                None,
                Arc::new(vec![ObjectGroup {
                    from_item_id: Uuid::nil(),
                    rez_parameter: None,
                    parts: vec![part],
                }]),
                None,
            )
            .expect("the frame"),
        );

        // The dead-URI remote connector the method rule's open half uses:
        // `GetMetadataPostHandler` reads no service — the found record names
        // the region's gate as the only one on this name — so no case reaches
        // the URI and the connector's only job here is the enabled gate.
        let config = Config::parse(
            "[Modules]\nExperienceServices = RemoteExperienceServicesConnector\n\
             [ExperienceService]\nExperienceServerURI = http://127.0.0.1:1\n",
        )
        .expect("the config parses");
        let client = ExperienceClient::open(&config)
            .await
            .expect("the remote connector opens");
        assert!(client.enabled(), "the gate `RegionLoaded` 98–105 arms");
        let caps = Arc::new(ExperienceCaps::new(client, GroupsClient::default()));
        caps.bind_metadata_scene(Arc::new(FrameMetadataScene::new(Arc::clone(&frame))));

        async fn ask_metadata(caps: &Arc<ExperienceCaps>, object: Uuid, item: Uuid) -> String {
            let body = format!(
                "<llsd><map><key>object-id</key><uuid>{object}</uuid>\
                 <key>item-id</key><uuid>{item}</uuid></map></llsd>"
            );
            let answer = (caps.service())(CapExchange {
                name: GET_METADATA.to_owned(),
                path: format!("/caps/{GET_METADATA}"),
                method: "POST".to_owned(),
                query: String::new(),
                range: None,
                body: body.as_bytes().to_vec(),
                agent_id: Uuid::nil(),
                peer: None,
            })
            .await;
            assert!(
                answer.handled,
                "GetMetadata POST: the handler answers where a non-POST misses"
            );
            assert_eq!(answer.status, StatusCode::OK);
            body_of(&answer)
        }

        assert_eq!(
            ask_metadata(&caps, object, item).await,
            format!("<llsd><map><key>experience</key><uuid>{carried}</uuid></map></llsd>"),
            "the placed row answers the id it carries"
        );
        assert_eq!(
            ask_metadata(&caps, object, bare).await,
            "<llsd><map></map></llsd>",
            "a placed row whose id is the zero UUID answers the empty map, the third document"
        );
        for (object, item, why) in [
            (stranger, item, "an object the scene does not hold"),
            (object, stranger, "an item the part does not hold"),
            (
                Uuid::nil(),
                Uuid::nil(),
                "the nil pair the two absent keys coerce to",
            ),
        ] {
            assert_eq!(
                ask_metadata(&caps, object, item).await,
                "<llsd><undef/></llsd>",
                "{why} answers the capture's undef literal"
            );
        }
    }

    /// Every recorded write row, replayed through the real path: `ExperienceCaps`
    /// over a client pointed at the recorded service and a groups client pointed
    /// at the recorded powers, driven through `service` with the recorded name,
    /// path, method, query, body and agent. The status, the content type, the
    /// whole body and its digest are compared with the pin's, the forms the
    /// client posted across the row are compared with the forms the pin's own
    /// connector posted for the same data, and the shape facts a create row
    /// records beside its id token — `created_count` and `created_id_versions` —
    /// are asserted against the ids this run's client posted, so the generated
    /// id's version nibble is compared and not only tokenised away.
    ///
    /// A port that answered the miss for a PUT, built the answer from the cache
    /// instead of the body, clamped the maturity on one side only, replaced
    /// `properties` wholesale, wrote the group for a non-owner, parsed the
    /// extended metadata without decoding it, answered the empty map where the
    /// pin answers the undef, or created on a refused POST goes red on the row it
    /// diverges from.
    ///
    /// The content type is compared on the `registered` rows and measured on
    /// the `served` ones: the two POST caps' recorded type is the one
    /// `BaseHttpServer` 729 assigns from the handler's `ContentType`
    /// (`BaseRequestHandler` 36-39: `application/xml`), and this side answers
    /// this module's [`CONTENT_TYPE`], which is a difference on the wire this
    /// item records in [docs/found/Q669.md] and does not fix, because every
    /// cap in the family answers through the same constant and moving it moves
    /// the two merged captures. [`WRITE_CONTENT_TYPE`] names both values and
    /// the replay asserts each side, so the field the served rows used to skip
    /// is measured rather than only described.
    #[tokio::test]
    async fn every_recorded_write_row_answers_the_pinned_values() {
        let fixture = write_fixture();
        let cases = fixture["cases"].as_array().expect("the cases");
        assert!(!cases.is_empty(), "the capture recorded no case");
        let mut replayed = 0;
        let mut skipped = 0;
        let mut deviated = 0;
        for case in cases {
            let label = case["label"]
                .as_str()
                .unwrap_or_else(|| panic!("a recorded row without a label"));
            if WRITE_NOT_REPLAYED
                .iter()
                .any(|(skipped, _)| *skipped == label)
            {
                skipped += 1;
                continue;
            }
            replayed += 1;
            let cap = case["cap"]
                .as_str()
                .unwrap_or_else(|| panic!("{label}: no cap"));
            let agent = Uuid::parse_str(
                case["agent"]
                    .as_str()
                    .unwrap_or_else(|| panic!("{label}: no agent")),
            )
            .unwrap_or_else(|_| panic!("{label}: an agent that is not a uuid"));

            let mut replies = HashMap::new();
            let mut recorded_forms = std::collections::BTreeSet::new();
            for wire in case["wire"].as_array().expect("the wire rows") {
                assert!(
                    !wire["threw"].as_bool().unwrap_or(false),
                    "{label}: the capture's own service call threw {}",
                    wire["threw_type"].as_str().unwrap_or("?")
                );
                let form = wire["form"]
                    .as_str()
                    .unwrap_or_else(|| panic!("{label}: a recorded service call with no form"));
                let reply = wire["reply"]
                    .as_str()
                    .unwrap_or_else(|| panic!("{label}: a recorded call with no reply"));
                recorded_forms.insert(form.to_owned());
                replies.insert(form.to_owned(), hex(reply));
            }

            let powers = case["powers"].as_object().cloned().unwrap_or_default();
            let (stub, port, task) = CapsStub::spawn(replies, groups_document(&powers)).await;
            let policy = case["policy"].as_str();
            let acquire = match policy {
                Some(policy) => format!("[Experience]\nExperienceCreators={policy}\n"),
                None => String::new(),
            };
            let config = Config::parse(&format!(
                "[Modules]\nExperienceServices = RemoteExperienceServicesConnector\n\
                 [ExperienceService]\nExperienceServerURI = http://127.0.0.1:{port}\n\
                 {acquire}\
                 [Groups]\nEnabled = true\nModule = Groups Module V2\n\
                 ServicesConnectorModule = Groups Remote Service Connector\n\
                 GroupsServerURI = http://127.0.0.1:{port}\n"
            ))
            .unwrap();
            let client = ExperienceClient::open(&config).await.unwrap();
            assert!(client.enabled(), "{label}: the connector did not open");
            let groups = GroupsClient::from_config(&config).unwrap();
            let caps = Arc::new(ExperienceCaps::new(client.clone(), groups));

            // The acquire gate the row's policy switch reads. `Anyone` never
            // asks it; the default and `AdminsOnly` do, and the row's own
            // `estate_allowed`/`admin_allowed` say what the pin's stand-in
            // handlers answered.
            let permitted = case["estate_allowed"].as_bool().unwrap_or(true)
                && case["admin_allowed"].as_bool().unwrap_or(true);
            caps.bind_acquire(AcquireContext::new(
                &config,
                // The row's agent is the estate owner when the row's gate answered
                // yes and nobody when it answered no, which is the only pair of
                // answers this gate produces.
                write_gate(if permitted { agent } else { Uuid::nil() }),
            ));

            if case["cache_filled"].as_bool().unwrap_or(false) {
                client.fill_permissions(agent).await;
            }

            // The scene read the row's placement holds, bound once for the row
            // and not per step: the stand-in answers the placed pair and the
            // undef for every other id, so a handler that asked for an id the
            // request did not name answers the undef and the row goes red.
            let has_part = case["has_part"]
                .as_bool()
                .unwrap_or_else(|| panic!("{label}: the row carries no has_part"));
            let carried = case["part_experience"]
                .as_str()
                .and_then(|text| Uuid::parse_str(text).ok());
            assert!(
                !has_part || carried.is_some(),
                "{label}: the row placed a part whose experience id does not parse"
            );
            caps.bind_metadata_scene(Arc::new(WriteMetadataScene {
                object: Uuid::parse_str(WRITE_REPLAY_OBJECT).expect("a dashed uuid constant"),
                item: Uuid::parse_str(WRITE_REPLAY_ITEM).expect("a dashed uuid constant"),
                carries: if has_part { carried } else { None },
            }));

            let mut generated: Option<Uuid> = None;
            let mut posted: Vec<String> = Vec::new();

            // The one recorded answer this port does not give, and why. A row on
            // this table is compared with the refusal instead of with the
            // capture, and a row that is not on it and does not match the capture
            // fails above, so the table cannot grow quietly.
            let deviation = WRITE_DEVIATIONS
                .iter()
                .find(|(row, _, _)| *row == label)
                .map(|(_, why, status)| (*why, *status));

            for step in case["steps"].as_array().expect("the steps") {
                let kind = step["kind"].as_str().expect("a kind");
                let step_label = format!("{label} ({kind})");
                match kind {
                    "cap" => {
                        let method = step["method"].as_str().expect("a method").to_owned();
                        let query = step["query"]
                            .as_str()
                            .expect("a query")
                            .replace("{registered_path}", WRITE_REPLAY_PATH);
                        let body = step["request_body"]
                            .as_str()
                            .expect("a request body")
                            .replace("{registered_path}", WRITE_REPLAY_PATH)
                            .replace("{object_id}", WRITE_REPLAY_OBJECT)
                            .replace("{item_id}", WRITE_REPLAY_ITEM);
                        let answer = (caps.service())(CapExchange {
                            name: cap.to_owned(),
                            path: WRITE_REPLAY_PATH.to_owned(),
                            method,
                            query,
                            range: None,
                            body: body.as_bytes().to_vec(),
                            agent_id: agent,
                            peer: None,
                        })
                        .await;
                        assert!(answer.handled, "{step_label}: the cap did not answer");
                        if let Some((why, status)) = deviation {
                            assert_eq!(
                                answer.status.as_u16(),
                                status,
                                "{step_label}: {why} — the capture recorded {}",
                                step["status"].as_u64().expect("a status")
                            );
                            assert!(
                                answer.body.is_empty(),
                                "{step_label}: a refusal carries no body"
                            );
                            posted.extend(stub.take_forms());
                            continue;
                        }
                        assert_eq!(
                            answer.status.as_u16(),
                            step["status"].as_u64().expect("a status") as u16,
                            "{step_label}: the status differs"
                        );
                        if step["via"].as_str() == Some("registered") {
                            assert_eq!(
                                answer.content_type,
                                step["content_type"]
                                    .as_str()
                                    .unwrap_or_else(|| panic!("{step_label}: no content type")),
                                "{step_label}: the content type differs"
                            );
                        } else {
                            // The served rows' field is measured, not compared:
                            // the pin's layer answers the wire value the table
                            // names and this side answers the constant, and the
                            // difference between them is the recorded deviation
                            // the family decision has not made. Both sides are
                            // asserted so neither can move unmeasured.
                            let (pin_wire, ours) = WRITE_CONTENT_TYPE;
                            assert_eq!(
                                step["content_type"]
                                    .as_str()
                                    .unwrap_or_else(|| panic!("{step_label}: no content type")),
                                pin_wire,
                                "{step_label}: the capture's served wire is not the value the \
                                 table names"
                            );
                            assert_eq!(
                                answer.content_type, ours,
                                "{step_label}: this side no longer answers the value the table \
                                 names"
                            );
                        }
                        posted.extend(stub.take_forms());
                        generated = stub.generated();
                        let text = tokenise_generated(
                            &String::from_utf8(answer.body.clone()).expect("a UTF-8 body"),
                            &generated,
                        );
                        assert_eq!(
                            text,
                            step["body"].as_str().unwrap_or(""),
                            "{step_label}: the body differs"
                        );
                        assert_eq!(
                            text.len(),
                            step["body_length"].as_u64().expect("a length") as usize,
                            "{step_label}: the body length differs"
                        );
                        match step["body_sha256"].as_str() {
                            Some(sha) => {
                                // Over the tokenised text, which is what the
                                // capture digested: a create row's body carries
                                // the id this run generated where the pin's
                                // carries the one its run generated, and the
                                // token is the only thing the two agree on.
                                let digest: String = sha2::Sha256::digest(text.as_bytes())
                                    .iter()
                                    .map(|byte| format!("{byte:02x}"))
                                    .collect();
                                assert_eq!(digest, sha, "{step_label}: the digest differs");
                            }
                            None => assert!(
                                answer.body.is_empty(),
                                "{step_label}: the unwritten body answered bytes"
                            ),
                        }
                    }
                    "cache" => {
                        let want_allowed: Vec<Uuid> = step["allowed"]
                            .as_array()
                            .expect("the allowed list")
                            .iter()
                            .map(|id| Uuid::parse_str(id.as_str().expect("an allowed id")).unwrap())
                            .collect();
                        let want_blocked: Vec<Uuid> = step["blocked"]
                            .as_array()
                            .expect("the blocked list")
                            .iter()
                            .map(|id| Uuid::parse_str(id.as_str().expect("a blocked id")).unwrap())
                            .collect();
                        assert_eq!(
                            caps.allowed_experiences(agent),
                            want_allowed,
                            "{step_label}: the allowed list differs"
                        );
                        assert_eq!(
                            caps.blocked_experiences(agent),
                            want_blocked,
                            "{step_label}: the blocked list differs"
                        );
                    }
                    "owned" | "written" => {
                        // Both are the service's own holdings: the stub answers
                        // the owned list from the recorded reply and the written
                        // row from the form the client posted, which the form
                        // comparison at the end of the row checks.
                    }
                    other => panic!("{label}: an unknown step kind {other}"),
                }
            }

            let posted: std::collections::BTreeSet<String> = stub
                .take_forms()
                .into_iter()
                .chain(posted)
                .map(|form| tokenise_generated(&form, &generated))
                .collect();
            if deviation.is_some() {
                // A refusal before the first read posts nothing, which is the
                // other half of the deviation: the pin read the service and this
                // side did not.
                assert!(
                    posted.is_empty(),
                    "{label}: the deviating row posted {posted:?}"
                );
            } else {
                assert_eq!(
                    posted, recorded_forms,
                    "{label}: the forms the client posted are not the forms the pin's connector \
                     posted for the same data"
                );
            }
            // The shape facts the tokenisation erases. The answer comparison
            // above runs with this run's created id substituted by the token,
            // so the generated id's own shape is compared nowhere else; the row
            // records it beside the token (`WriteCases.cs` 1413–1420, "the facts
            // a replay can check"), the pin's count being its service's own
            // `LastWritten` record (1620) and this run's being the create forms
            // its client posted. `created_id_versions` is the version nibble at
            // the position a dashed uuid puts it (index 14), which is what says
            // whether this side's `Uuid::new_v4()` (851) is the same shape as
            // the pin's `UUID.Random()` (293).
            let created_count = case["created_count"]
                .as_u64()
                .unwrap_or_else(|| panic!("{label}: the row carries no created_count"));
            let created_versions: Vec<String> = case["created_id_versions"]
                .as_array()
                .unwrap_or_else(|| panic!("{label}: the row carries no created_id_versions"))
                .iter()
                .map(|version| {
                    version
                        .as_str()
                        .unwrap_or_else(|| panic!("{label}: a version nibble that is not a string"))
                        .to_owned()
                })
                .collect();
            let run_created = stub.created_ids();
            assert_eq!(
                run_created.len(),
                created_count as usize,
                "{label}: the pin's run created {created_count} id(s) and this run created {}",
                run_created.len()
            );
            let run_versions: Vec<String> = run_created
                .iter()
                .map(|id| id.to_string()[14..15].to_owned())
                .collect();
            assert_eq!(
                run_versions, created_versions,
                "{label}: the ids this run created are not the shape the pin's run created"
            );
            if deviation.is_some() {
                deviated += 1;
            }
            task.abort();
        }
        // `replayed` counts every row that ran, the deviated one included: it ran
        // and answered the refusal the table names. `deviated` counts those
        // against the table, so a row that is on neither is caught by the first
        // and a row on the table that is not in the capture by the second.
        assert_eq!(
            replayed + skipped,
            cases.len(),
            "not every recorded row ran or is named as not replayed"
        );
        assert_eq!(
            deviated,
            WRITE_DEVIATIONS.len(),
            "a row named as a deviation is not in the capture"
        );
        assert_eq!(
            skipped,
            WRITE_NOT_REPLAYED.len(),
            "a row named as not replayed is not in the capture"
        );
        for (skipped, _) in WRITE_NOT_REPLAYED {
            assert!(
                cases
                    .iter()
                    .any(|case| case["label"].as_str() == Some(*skipped)),
                "{skipped}: a row named as not replayed is not in the capture"
            );
        }
    }

    /// How the oracle renders a recorded answer for the file: `WriteCases.cs`
    /// 265–269's `Shown`, in its own order, which matters because the backslash
    /// pass runs first and a literal `\n` in an answer is therefore `\\n` and
    /// not `<nel>`. The rendering is of the record and not of the behaviour —
    /// JSON carries a newline in a string without help — and it is mirrored here
    /// so the comparison below is against the bytes the file holds. One row of
    /// the 99 reaches it today (`AsString String:nel`), and a row that gains a
    /// control character without this mirror moving goes red rather than
    /// comparing two different spellings of one answer.
    fn shown(text: &str) -> String {
        text.replace('\\', "\\\\")
            .replace('\n', "<nel>")
            .replace('\r', "<car>")
            .replace('\t', "<vtab>")
    }

    /// The coercion rows the capture records but the row replay does not serve,
    /// each with why. A row is named here when the comparison below cannot be
    /// made against it, and the test asserts that the set it named and the set
    /// this carries are the same — so a row that leaves both fails, and a row
    /// named here that the capture drops fails.
    const WRITE_COERCIONS_NOT_COMPARED: &[(&str, &str)] = &[
        // A .NET type name, which a Rust `Llsd` variant has no counterpart for.
        // What these four pin — that the indexer's answer for a key the map does
        // not hold and `new OSD()` are one and the same base undef — is in the
        // record as the same XML and the same `AsString` and `AsUUID` answers,
        // and those two rows are compared.
        ("type", "Map:missing-key"),
        ("type", "Undef"),
        ("type", "String:Allow"),
        ("type", "Integer:42"),
        // The one row whose recorded XML does not carry the value:
        // `OSD.FromLong(long.MaxValue)` serialises as a binary, so the reparsed
        // value's `AsString` is the base64 and not the decimal. Its `AsUUID` row
        // carries and is compared, both answering the nil.
        ("AsString", "Long:max"),
    ];

    /// The capture's 116 coercion rows read back and compared, one accessor at
    /// a time. The oracle records each row's input as the LLSD XML a request body
    /// would carry it in and whether reparsing that XML answers the same
    /// accessor the same as the value did, so what this compares is Rust's own
    /// mirror of each accessor against the pin's own reading of it:
    /// [`osd_as_string`] is [`Llsd::to_osd_string`], [`osd_as_uuid`] is the
    /// parse the two id reads at 1047–1048 go through, [`osd_i32`] is Q616's
    /// `AsInteger` mirror and [`html_decode`] with [`html_encode`] are the two
    /// passes 1060 and 1129 make.
    ///
    /// Without this test the table is published and not asserted: the nine
    /// string forms that tell `AsUUID`'s looser rule apart from the static
    /// `UUID.Parse` the URL reads go through, the NaN, date, binary and uri
    /// readings, and the entity forms — the twelve each way, plus the
    /// seventeen nested-entity rows `HtmlDecode` answers on the shapes a later
    /// `&` cuts the candidate on — would rest on the oracle's own run and on
    /// nothing this crate checks.
    #[test]
    fn the_recorded_coercion_rows_answer_what_rust_mirrors_answer() {
        let fixture = write_fixture();
        let cases = fixture["coercions"].as_array().expect("the coercions");
        let mut compared = Vec::new();
        let mut named = Vec::new();

        for row in cases {
            let accessor = row["accessor"].as_str().expect("an accessor");
            let label = row["label"].as_str().expect("a label");
            if WRITE_COERCIONS_NOT_COMPARED
                .iter()
                .any(|(name, case)| *name == accessor && *case == label)
            {
                named.push((accessor.to_owned(), label.to_owned()));
                continue;
            }
            let answer = row["answer"]
                .as_str()
                .unwrap_or_else(|| panic!("{accessor} {label}: a recorded row with no answer"));
            assert!(
                row["carries"].as_bool().expect("a carries flag"),
                "{accessor} {label}: the row is compared but its recorded XML \
                     does not carry the value, so add it to \
                     WRITE_COERCIONS_NOT_COMPARED with why"
            );
            let xml = row["xml"].as_str().expect("a recorded input");
            let parsed = from_xml(xml.as_bytes()).unwrap_or_else(|error| {
                panic!("{accessor} {label}: the recorded input {xml} does not parse: {error}")
            });
            let got = match accessor {
                "AsString" => shown(&osd_as_string(&parsed)),
                "AsUUID" => format!("uuid {}", osd_as_uuid(&parsed)),
                "AsInteger" => osd_i32(&parsed)
                    .unwrap_or_else(|error| {
                        panic!("{accessor} {label}: Rust refused the value: {error:?}")
                    })
                    .to_string(),
                "HtmlDecode" | "HtmlEncode" => {
                    let Llsd::String(text) = &parsed else {
                        panic!("{accessor} {label}: an HTML row whose input is not a string")
                    };
                    if accessor == "HtmlDecode" {
                        shown(&html_decode(text))
                    } else {
                        shown(&html_encode(text))
                    }
                }
                other => panic!("{other} {label}: an accessor this crate does not mirror"),
            };
            assert_eq!(got, answer, "{accessor} {label}");
            compared.push((accessor.to_owned(), label.to_owned()));
        }

        // Every entry of the const is required to be in the capture, as
        // `WRITE_NOT_REPLAYED`'s own loop requires its rows. Filtering the const
        // through presence instead — which an earlier pass of this test did — let
        // a row the capture dropped disappear from both sides of the comparison
        // below and leave the test green, so the naming table could shrink
        // quietly beside the fixture.
        for (name, case) in WRITE_COERCIONS_NOT_COMPARED {
            assert!(
                cases.iter().any(|row| {
                    row["accessor"].as_str() == Some(*name) && row["label"].as_str() == Some(*case)
                }),
                "{name} {case}: a row this test named is not in the capture"
            );
        }
        let mut expected: Vec<(&str, &str)> = WRITE_COERCIONS_NOT_COMPARED.to_vec();
        // Sorted, because the capture's order is the oracle's case order and the
        // const's is the order this row reads: the two agree on the set and not
        // on the sequence.
        named.sort();
        expected.sort();
        assert_eq!(
            named,
            expected
                .iter()
                .map(|(name, case)| ((*name).to_owned(), (*case).to_owned()))
                .collect::<Vec<_>>(),
            "a row this test named is not in the capture"
        );
        assert_eq!(
            compared.len() + named.len(),
            cases.len(),
            "a recorded coercion row is neither compared nor named"
        );
        assert!(
            !compared.is_empty() && !named.is_empty(),
            "both sides of the comparison are empty, so nothing was measured"
        );
    }

    /// `html_decode`'s entity scan at the buffer edge, which no capture row
    /// reaches: every recorded row carries its `&` with the `;` inside the
    /// text, so the no-terminator branch never runs with the `&` on the last
    /// byte. A body ending in a bare `&` is ordinary input, and the contract
    /// the capture's `unknown` row measures — what cannot be decoded stays as
    /// the text it is — covers it: the candidate walk runs over the empty
    /// slice at the body's end, so the `&` answers as literal text with no
    /// walk past the end to panic in a debug build. The fourth case pins the
    /// refused-candidate branch: a `;` far from the `&` closes a candidate
    /// `decode_entity` refuses, and the pin leaves an undecodable entity
    /// standing as the text it is.
    #[test]
    fn html_decode_answers_a_bare_ampersand_at_the_end_of_the_body() {
        assert_eq!(html_decode("a&"), "a&");
        assert_eq!(html_decode("&&&"), "&&&");
        assert_eq!(html_decode("&"), "&");
        let distant_semicolon = format!("&{};", "x".repeat(40));
        assert_eq!(html_decode(&distant_semicolon), distant_semicolon);
    }

    /// The nested-entity rows of the capture, named as the coercion test names
    /// the rows it does not compare: every name must be a row the capture
    /// holds, and every nested-entity row the capture holds must be named
    /// here, so the table cannot shrink quietly beside the fixture.
    const NESTED_ENTITY_ROWS: &[&str] = &[
        "nested-double-amp",
        "nested-cut-unknown",
        "nested-unknown-first",
        "nested-tail",
        "nested-filler-1",
        "nested-filler-2",
        "nested-filler-3",
        "nested-filler-5",
        "nested-filler-10",
        "nested-filler-15",
        "nested-filler-20",
        "nested-filler-27",
        "nested-filler-28",
        "nested-filler-31",
        "nested-filler-32",
        "nested-filler-33",
        "nested-filler-40",
    ];

    /// The nested-entity shapes the pin probe measured, read back from the rows
    /// the oracle recorded for them: a `&` whose candidate a later `&` cuts
    /// answers the `&` as literal text, so `&&amp;` answers `&&` and `&` + a
    /// run of fillers + `&amp;` answers the run as text and the nested entity
    /// decoded at every filler. The probe (Open questions in
    /// [docs/found/Q669.md](../../../docs/found/Q669.md) names its command,
    /// its assembly and its twelve-of-twelve controls) measured the shapes off
    /// the same `System.Web.HttpUtility` the oracle resolves at runtime, and
    /// the fixture now carries them as `HtmlDecode` coercions, so what this
    /// test asserts is the capture's bytes and not a scratch run's. The
    /// bounded-window scan this replaced agreed with the pin only from filler
    /// 29 up and swallowed at 28 and below, and the swallow — a candidate read
    /// to its `;` across any nested `&` — reddens this test at its first case.
    #[test]
    fn html_decode_answers_the_nested_entity_shapes_the_pin_measured() {
        let fixture = write_fixture();
        let cases = fixture["coercions"].as_array().expect("the coercions");
        let mut measured = Vec::new();
        for row in cases {
            if row["accessor"].as_str() != Some("HtmlDecode") {
                continue;
            }
            let label = row["label"]
                .as_str()
                .unwrap_or_else(|| panic!("an HtmlDecode row without a label"));
            if !NESTED_ENTITY_ROWS.contains(&label) {
                continue;
            }
            let answer = row["answer"]
                .as_str()
                .unwrap_or_else(|| panic!("{label}: a recorded row with no answer"));
            assert!(
                row["carries"].as_bool().unwrap_or(false),
                "{label}: the row's recorded XML does not carry the value"
            );
            let xml = row["xml"]
                .as_str()
                .unwrap_or_else(|| panic!("{label}: no recorded input"));
            let parsed = from_xml(xml.as_bytes()).unwrap_or_else(|error| {
                panic!("{label}: the recorded input does not parse: {error}")
            });
            let Llsd::String(text) = &parsed else {
                panic!("{label}: a nested-entity row whose input is not a string")
            };
            assert_eq!(
                shown(&html_decode(text)),
                answer,
                "{label}: the pin answers the nested-entity shape differently"
            );
            measured.push(label.to_owned());
        }
        for name in NESTED_ENTITY_ROWS {
            assert!(
                measured.iter().any(|row| row.as_str() == *name),
                "{name}: a row this test named is not in the capture"
            );
        }
        assert_eq!(
            measured.len(),
            NESTED_ENTITY_ROWS.len(),
            "a nested-entity row the capture holds is not named here"
        );
    }

    /// The rows this replay does not serve, and why each one is not.
    ///
    /// Every entry is a row whose acquire answer comes from a gate this replay's
    /// stand-in cannot produce, so the row is recorded and the switch behind it
    /// is covered by `the_acquire_policy_switch_answers_the_three_policies`
    /// instead. A row that is not on this list and does not run fails the test
    /// above, so the list cannot grow quietly.
    const WRITE_NOT_REPLAYED: &[(&str, &str)] = &[(
        "adminsonly permits an administrator",
        "`IsAdministrator` 347 reads the gate's god path, which this replay's \
             estate-owner gate does not answer true for",
    )];

    /// The recorded rows this port answers differently from the pin, each with
    /// why and with the status this side gives.
    ///
    /// The one entry is the body sniff. `UpdateExperiencePostHandler` 1045 reads
    /// through `OSDParser.Deserialize`, which sniffs the format and hands a JSON
    /// body to LitJson, so the pin parses it and answers the row; Ferroan's
    /// [`parse_body`] carries the same sniff and no JSON parser, so a JSON body
    /// answers the refusal. Q616 recorded the same sniff against the same
    /// fallback for the region-info writes and its deviation is in
    /// [docs/found/Q616.md]; this row is the experience cap's share of it, and
    /// [docs/found/Q669.md] carries it. Fixing it is a JSON parser for the
    /// region's cap bodies, which is not this row's scope.
    const WRITE_DEVIATIONS: &[(&str, &str, u16)] = &[(
        "a JSON body is the pin's LitJson fallback",
        "1045's sniff hands a JSON body to LitJson and [`parse_body`] carries no \
         JSON parser (deviation recorded in docs/found/Q616.md and Q669.md)",
        500,
    )];

    /// The per-field wire difference the served rows carry, named beside
    /// [`WRITE_DEVIATIONS`] and measured instead of compared: the two POST
    /// caps are served over the loopback `BaseHttpServer`, whose 729 assigns
    /// the response's content type from the handler's `ContentType` before it
    /// dispatches and `BaseRequestHandler` 36–39 defaults that to
    /// `application/xml`, while every answer in this module carries
    /// [`CONTENT_TYPE`], `OSHttpServer.HttpResponse`'s own default. The pair
    /// is (the value the capture records on the served rows, the value this
    /// side answers), and the replay asserts both: a capture that recorded
    /// another pin wire, or a constant moved, reddens the replay until the
    /// family decision — open question (b) in [docs/found/Q669.md] — is made.
    const WRITE_CONTENT_TYPE: (&str, &str) = ("application/xml", CONTENT_TYPE);
}
