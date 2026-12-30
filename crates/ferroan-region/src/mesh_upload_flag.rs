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
// Ported to Rust for Ferroan from
//   Source/OpenSim.Region.ClientStack.LindenCaps/MeshUploadFlagModule.cs
//   (Enabled 49 and 55-58, Initialise 60-71, AddRegion 73-80, RegisterCaps
//   109-119, MeshUploadFlag 122-135)
//   Source/OpenSim.Server.RegionServer/AppData/RegionServerDefaults.ini (1139-1143)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The `MeshUploadFlag` capability: the one word a viewer reads to decide
//! whether to offer a mesh upload at all (`Q919`).
//!
//! `MeshUploadFlagModule` is a non-shared region module whose `Enabled` starts
//! true in its constructor (55-58) and whose `Initialise` (60-71) returns
//! without touching it when the configuration holds no `[Mesh]` section, and
//! otherwise reads `AllowMeshUpload` through Nini's `GetBoolean` with `Enabled`
//! itself as the default. The pin's own shipped configuration carries
//! `[Mesh] AllowMeshUpload = true` (`RegionServerDefaults.ini` 1139-1143), so a
//! stock region has the flag on; `AddRegion` (73-80) then subscribes
//! `RegisterCaps` (109-119), which puts the name on every agent's cap set at a
//! random path. A viewer that is not given the path greys the menu entry out,
//! which is why the grant matters more than the answer.
//!
//! The answer itself is one word. `MeshUploadFlag` (122-135) is a plain
//! `SimpleStreamHandler`, so unlike the three build-window caps it reads no
//! body: a verb other than `GET` is the 404 at 125-129 with an untouched
//! buffer, and a `GET` answers `{"mesh_upload_status": "valid"}` serialised by
//! `OSDParser.SerializeLLSDXmlString` (133) — the spaced form
//! [`ferroan_llsd::to_xml_spaced`] writes and the media cap's get already
//! answers with — under the layer's default content type, since the handler
//! sets none.
//!
//! Nini answers only the case-insensitive words `true` and `false` and throws
//! `ArgumentException` on anything else, and nothing catches that throw on the
//! way out: the same chain [`crate::object_media::enabled`] records, where
//! `RegionModulesControllerPlugin.cs` 401 calls `Initialise` with no `try`,
//! `OpenSimBase.cs` 457 calls `AddRegionToModules` with none, and
//! `LoadRegionsPlugin.cs` 131 calls `CreateRegion` with none. So `[Mesh]
//! AllowMeshUpload = yes` ends that region's startup at the pin, and Ferroan
//! refuses the same start with a structured config error rather than reading it
//! as false. The default differs from the media module's in one place worth
//! naming: a `[Mesh]` section **without** the key leaves the flag on here,
//! because `Initialise` passes `Enabled` — true — as the default, where
//! `MoapModule.Initialise` passes false.

use std::sync::Arc;

use axum::http::StatusCode;
use ferroan_client::{CapAnswer, CapGrantSet, CapService, CapTarget};
use ferroan_config::Config;
use ferroan_llsd::{Llsd, Map, to_xml_spaced};

use crate::config::RegionConfigError;

/// `[Mesh]`, the section `Initialise` reads (62).
const SECTION: &str = "Mesh";
/// The key inside it (69), and the shipped value beside it
/// (`RegionServerDefaults.ini` 1143).
const ENABLED_KEY: &str = "AllowMeshUpload";
/// The name `RegisterCaps` registers (111).
pub const MESH_UPLOAD_FLAG_CAP: &str = "MeshUploadFlag";
/// The layer's default, written because the handler sets no content type
/// (`OSHttpServer/HttpResponse.cs` 10), as [`crate::estate_access`] records the
/// same value for the same reason.
const CONTENT_TYPE: &str = "text/html;charset=UTF-8";
/// The one entry the reply map holds (132).
const STATUS_KEY: &str = "mesh_upload_status";
const STATUS_VALUE: &str = "valid";

/// `MeshUploadFlagModule.Initialise` (60-71). The field starts true, so an
/// absent section leaves the module on, and a section without the key leaves it
/// on too: `GetBoolean` is handed `Enabled` as its default (69).
pub fn enabled(config: &Config) -> Result<bool, RegionConfigError> {
    if !config.section_names().any(|name| name == SECTION) {
        return Ok(true);
    }
    crate::config::boolean_or(config, SECTION, ENABLED_KEY, true)
}

/// Grant the name `RegisterCaps` registers when the module is on. It becomes a
/// random path per agent, as `"/" + UUID.Random()` does (112). An `Err` is the
/// Nini throw `enabled` reports: the region does not start, so there is no seed
/// to grant into.
pub fn grant(grants: &mut CapGrantSet, config: &Config) -> Result<(), RegionConfigError> {
    if !enabled(config)? {
        return Ok(());
    }
    grants.grant(MESH_UPLOAD_FLAG_CAP, CapTarget::Local);
    Ok(())
}

/// The capability handler. It holds no state and no scene: the pin's handler
/// reads neither the agent nor the scene, which is why the commented-out
/// alternative at 113-118 — the one that would take an `agentID` — is not the
/// one that runs.
pub fn mesh_upload_flag_service() -> CapService {
    Arc::new(|exchange| {
        Box::pin(async move {
            if exchange.name != MESH_UPLOAD_FLAG_CAP {
                return CapAnswer::miss();
            }
            if exchange.method != "GET" {
                return answer(StatusCode::NOT_FOUND, Vec::new());
            }
            let mut map = Map::new();
            map.insert(STATUS_KEY.to_owned(), Llsd::String(STATUS_VALUE.to_owned()));
            answer(StatusCode::OK, to_xml_spaced(&Llsd::Map(map)))
        })
    })
}

fn answer(status: StatusCode, body: Vec<u8>) -> CapAnswer {
    CapAnswer {
        handled: true,
        status,
        content_type: CONTENT_TYPE.to_owned(),
        body,
        content_range: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroan_client::CapExchange;
    use uuid::Uuid;

    /// The words a region's ini carries, as `Config::parse` reads them.
    fn config(mesh: &str) -> Config {
        let text = match mesh {
            "" => "[Network]\nhttp_listener_port=9100\n".to_owned(),
            other => format!("[Network]\nhttp_listener_port=9100\n[Mesh]\n{other}\n"),
        };
        Config::parse(&text).expect("config")
    }

    fn grants(mesh: &str) -> Result<CapGrantSet, RegionConfigError> {
        let config = config(mesh);
        let mut set = CapGrantSet::default();
        grant(&mut set, &config)?;
        Ok(set)
    }

    async fn call(name: &str, method: &str) -> CapAnswer {
        let exchange = CapExchange {
            name: name.to_owned(),
            path: format!("/CAPS/{name}"),
            method: method.to_owned(),
            query: String::new(),
            range: None,
            body: Vec::new(),
            agent_id: Uuid::nil(),
            peer: None,
        };
        mesh_upload_flag_service()(exchange).await
    }

    /// `Initialise` (60-71) returns without touching `Enabled` when the
    /// configuration holds no `[Mesh]` section, and the field is true from the
    /// constructor (55-58). This is the shipped region's shape: the pin's own
    /// `RegionServerDefaults.ini` 1139-1143 carries the section and the key, but
    /// a region whose ini omits both has the flag on and the grant with it.
    #[test]
    fn no_mesh_section_leaves_the_flag_on() {
        assert!(enabled(&config("")).expect("no section is readable"));
        assert!(grants("").expect("grants").contains(MESH_UPLOAD_FLAG_CAP));
    }

    /// A `[Mesh]` section **without** the key also leaves it on, because
    /// `Initialise` passes `Enabled` — true — as `GetBoolean`'s default (69).
    /// `MoapModule.Initialise` passes false for the same read, so the two
    /// modules part company here and the test names which side this is.
    #[test]
    fn a_mesh_section_without_the_key_leaves_the_flag_on() {
        let config = config("LevelUpload = 0");
        assert!(enabled(&config).expect("another key is readable"));
        assert!(
            grants("LevelUpload = 0")
                .expect("grants")
                .contains(MESH_UPLOAD_FLAG_CAP)
        );
    }

    /// The two words Nini answers, in the case it answers them in: `GetBoolean`
    /// lower-cases before comparing, so `TRUE` and `False` read as they are
    /// spelled and the grant follows the reading.
    #[test]
    fn the_two_words_nini_answers_are_read_whatever_the_case() {
        for (text, expected) in [
            ("AllowMeshUpload = true", true),
            ("AllowMeshUpload = TRUE", true),
            ("AllowMeshUpload = True", true),
            ("AllowMeshUpload = false", false),
            ("AllowMeshUpload = FALSE", false),
            ("AllowMeshUpload = False", false),
        ] {
            assert_eq!(
                enabled(&config(text)).expect("a word Nini answers"),
                expected,
                "{text}"
            );
            assert_eq!(
                grants(text).expect("grants").contains(MESH_UPLOAD_FLAG_CAP),
                expected,
                "{text} granted what the reading refuses"
            );
        }
    }

    /// A value that is neither word throws `ArgumentException` out of Nini and
    /// nothing catches it on the way out — `RegionModulesControllerPlugin.cs`
    /// 401 calls `Initialise` with no `try`, `OpenSimBase.cs` 457 calls
    /// `AddRegionToModules` with none, and `LoadRegionsPlugin.cs` 131 calls
    /// `CreateRegion` with none — so at the pin the region's startup ends there. Ferroan refuses the same start with a structured error rather than
    /// reading `yes` as false, which would grant a name the pin never reached.
    #[test]
    fn a_value_nini_will_not_read_stops_the_start() {
        for text in [
            "AllowMeshUpload = yes",
            "AllowMeshUpload = 1",
            "AllowMeshUpload =",
            "AllowMeshUpload = truely",
        ] {
            let error = enabled(&config(text)).expect_err("Nini throws on this");
            assert!(
                error.to_string().contains(ENABLED_KEY),
                "{text} reported without naming the key: {error}"
            );
            assert!(
                grants(text).is_err(),
                "{text} granted a name the pin's startup never reached"
            );
        }
    }

    /// `MeshUploadFlag` (122-135): a `GET` answers the one entry `SerializeLLSDXmlString`
    /// writes for `{"mesh_upload_status": "valid"}` under the layer's default
    /// content type, the handler setting none. The body is compared whole and
    /// not parsed, because the spacing is the difference between this entry
    /// point and `to_xml` and a round trip through a reader would not show it.
    #[tokio::test]
    async fn a_get_answers_the_one_word_the_viewer_reads() {
        let answer = call(MESH_UPLOAD_FLAG_CAP, "GET").await;
        assert!(answer.handled);
        assert_eq!(answer.status, StatusCode::OK);
        assert_eq!(answer.content_type, CONTENT_TYPE);
        assert_eq!(
            String::from_utf8(answer.body).expect("utf-8"),
            "<llsd><map><key>mesh_upload_status</key><string>valid</string></map></llsd>"
        );
    }

    /// 125-129: a verb other than the handler's own is the 404 and the buffer is
    /// untouched, so the body is empty. The handler reads no body at all — it is
    /// a `SimpleStreamHandler` and not an `OSDMap` one — so a `POST` carrying a
    /// request is refused the same way.
    #[tokio::test]
    async fn another_verb_is_a_404_with_no_body() {
        for method in ["POST", "PUT", "DELETE", "get", "Get"] {
            let answer = call(MESH_UPLOAD_FLAG_CAP, method).await;
            assert_eq!(answer.status, StatusCode::NOT_FOUND, "{method}");
            assert!(answer.body.is_empty(), "{method} carried a body");
        }
    }

    /// The registry routes by name, and a handler that answered another name
    /// would take a request the pin leaves to the cap that owns it.
    #[tokio::test]
    async fn another_name_is_not_this_handler() {
        for name in [
            "MeshUploadFlag ",
            "meshuploadflag",
            "GetObjectCost",
            "MeshUpload",
            "",
        ] {
            assert!(!call(name, "GET").await.handled, "{name:?} was taken");
        }
    }
}
