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
//   Source/OpenSim.Region.CoreModules/World/WorldMap/WorldMapModule.cs
//     (GetAndSendBlocksInternal 1059-1063, the GetRegionRange call;
//     Initialise 138-154, AddHandlers 227-247, OnRegisterCaps 269-273,
//     MapLayerRequest 284-295, GetOSDMapLayerResponse 301-311,
//     OnHTTPGetMapImage 1152-1237 and IsJpeg 1242-1245)
//   Source/OpenSim.Region.CoreModules/World/WorldMap/MapSearchModule.cs
//     (OnMapNameRequestHandler 96-163, the GetRegionsByName call at 122)
//   Source/OpenSim.Services.Connectors/Grid/GridServicesConnector.cs
//     (GetRegionRange 425-474 and GetRegionsByName 373-419, whose catches
//      answer an empty list)
//   Source/OpenSim.Capabilities/LLSDMapLayerResponse.cs (30-38),
//     LLSDMapLayer.cs (32-39), LLSDMapRequest.cs (30-33),
//     LLSDHelpers.cs (39-53, 69-139) and LLSD.cs (127, 165-169), which are what
//     MapLayerRequest's body is serialized by; those five are read, not copied
//   Source/OpenSim.Framework.Servers.HttpServer/OSHttpServer/HttpResponse.cs
//     (10, the default content type the handler's answer carries)
//   Source/OpenSim.Framework.Servers.HttpServer/BaseHttpServer.cs
//     (IndexPHPHandler 2286-2346, whose ProcessRequest 2296-2345 is the
//     dispatcher index_php ports, and the method table's
//     AddIndexPHPMethodHandler 522 and TryGetIndexPHPMethodHandler 532)
//   Source/OpenSim.Data.PGSQL/PGSQLSimulationData.cs (1129 and 1682, the
//     regionsettings map_tile_ID column behind TerrainImageID)
//   Source/OpenSim.Framework/Util.cs (2154-2174, GetConfigVarFromSections)
//   Source/OpenSim.Services.HypergridService/GatekeeperService.cs (277-279,
//     the same method name the linking grid builds)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// The queue, the spam block and the replies live in
// crates/ferroan-client/src/world_map.rs. This module holds the rectangle query
// behind it, which is what `m_scene.GridService` is in C#, and the module's two
// HTTP surfaces and its four configuration keys.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The world map's region side: the rectangle query the block worker asks, the
//! name query the name worker asks, and the module's two HTTP surfaces.
//!
//! [`GridMapBlocks`] is the rectangle query and [`GridMapNames`] the name one.
//! [`WorldMapSettings`] is what `WorldMapModule.Initialise` (138–154) reads,
//! [`map_layer_service`] is the `MapLayer` capability `OnRegisterCaps` (272)
//! registers, and [`RegionImage`] is the `regionImage` method `AddHandlers`
//! (231–235) registers on `index.php?method=`. The blacklist `OnRegionUp`
//! (1690–1697) clears and the local region geometry the map export reads are
//! not here; [docs/found/Q646.md](../../../docs/found/Q646.md) says why neither
//! is.
//!
//! `WorldMapModule` reads `m_scene.GridService.GetRegionRange(scopeID,
//! minX * RegionSize, maxX * RegionSize, minY * RegionSize, maxY * RegionSize)`
//! (WorldMapModule.cs 1059-1063). On a region that interface is a
//! `GridServicesConnector`, whose `GetRegionRange` posts the rectangle to Robust
//! and answers an empty list when the call fails, when the reply is empty, or
//! when one row cannot be read (GridServicesConnector.cs 438-473). So a failed
//! query is an empty range here too, and the world map turns that into its
//! single-cell `NonExistent` answer rather than an error.
//!
//! `MapSearchModule` reads the same interface's `GetRegionsByName(scopeID,
//! mapName, 20)` (MapSearchModule.cs 122), through the connector's
//! `get_regions_by_name` post and the same catch that answers an empty list
//! (GridServicesConnector.cs 373-419). A failed search is zero matches here
//! too, and the module turns that into its closing block alone.

use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::extract::RawQuery;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::any;

use ferroan_client::{CapAnswer, CapService, MapBlockRow, MapBlockSource, MapNameSource};
use uuid::Uuid;

use crate::config::RegionConfig;
use crate::grid::GridClient;
use crate::remote_asset::AssetClient;

/// `m_scene.GridService` for the world map.
#[derive(Clone)]
pub struct GridMapBlocks {
    grid: GridClient,
}

impl GridMapBlocks {
    /// As `GridNames::new`: the source `WorldMap::start` runs its one worker on.
    pub fn new(config: &RegionConfig) -> Arc<Self> {
        Arc::new(Self {
            grid: GridClient::new(config),
        })
    }
}

/// `m_scene.GridService` for the map name search: `MapSearchModule` asks the
/// same interface `WorldMapModule` does (MapSearchModule.cs 122), through the
/// same connector method shape and the same catch that answers an empty list.
#[derive(Clone)]
pub struct GridMapNames {
    grid: GridClient,
}

impl GridMapNames {
    /// As [`GridMapBlocks::new`]: the source `WorldMap::start` runs its name
    /// worker on.
    pub fn new(config: &RegionConfig) -> Arc<Self> {
        Arc::new(Self {
            grid: GridClient::new(config),
        })
    }
}

impl MapNameSource for GridMapNames {
    fn names(
        &self,
        scope: Uuid,
        name: &str,
        max: usize,
    ) -> Pin<Box<dyn Future<Output = Vec<MapBlockRow>> + Send + '_>> {
        // The searched text is owned before the future is boxed: the trait's
        // boxed future outlives the `&str` it was handed, and a search is at
        // most 254 characters (the packet field's own bound), so the copy is
        // one small allocation per search rather than a lifetime the boxed
        // future cannot carry.
        let name = name.to_owned();
        Box::pin(async move {
            match self.grid.regions_by_name(scope, &name, max).await {
                Ok(rows) => rows,
                Err(error) => {
                    // The connector logs and answers `[]` (GridServicesConnector.cs
                    // 412-417). A search the grid will not answer is zero matches,
                    // not a failure the worker can act on: the module still closes
                    // the search with its final block, and alerts when the flags
                    // say so (MapSearchModule.cs 146-160).
                    tracing::warn!(
                        scope = %scope,
                        name = %name,
                        max,
                        "grid name search failed: {error}"
                    );
                    Vec::new()
                }
            }
        })
    }
}

impl MapBlockSource for GridMapBlocks {
    fn range(
        &self,
        scope: Uuid,
        min_x: i32,
        max_x: i32,
        min_y: i32,
        max_y: i32,
    ) -> Pin<Box<dyn Future<Output = Vec<MapBlockRow>> + Send + '_>> {
        Box::pin(async move {
            match self
                .grid
                .region_range(scope, min_x, max_x, min_y, max_y)
                .await
            {
                Ok(rows) => rows,
                Err(error) => {
                    // The connector logs and answers `[]` (468-473). A range the
                    // grid will not answer is an empty range, not a failure the
                    // circuit can act on.
                    tracing::warn!(
                        min_x,
                        max_x,
                        min_y,
                        max_y,
                        "grid region range failed: {error}"
                    );
                    Vec::new()
                }
            }
        })
    }
}

/// `WorldMapModule.Initialise` (138–154) at Pin10: the four keys the module
/// reads from `["Map", "Startup"]`, resolved once at startup.
///
/// Nothing in this crate reads the four yet. `LocalV1MapAssets` belongs to
/// P5.58 (Q674), which writes the settings row's map tile ids, and the two
/// export keys and the blacklist expiry belong to the map export and to
/// P5.56 (Q744). They are read here because the row that lands them reads them
/// from the same resolved settings, and because reading a key is itself an
/// observable: a value Nini refuses ends the region's startup at the pin, as
/// [`world_map_settings`](crate::config) refuses it here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorldMapSettings {
    /// `BlacklistTimeout` in seconds times 1000 (146–147): the expiry a
    /// blacklist entry carries. The pin's field is an `int` (88), so its
    /// `*= 1000` wraps past 2,147,483 seconds; this reproduces the wrap.
    pub blacklist_timeout_ms: i32,
    /// `ExportMapAddScale` (148–149): the exported map carries its scale in
    /// metres. Default false.
    pub export_map_add_scale: bool,
    /// `ExportMapAddRegionName` (150–151): the exported map carries the region
    /// names. Default false.
    pub export_map_add_region_name: bool,
    /// `LocalV1MapAssets` (152–153): a generated map asset stays on the local
    /// cache. Default false, as the field initial at 95 is.
    pub local_v1_map_assets: bool,
}

impl Default for WorldMapSettings {
    fn default() -> Self {
        Self {
            // 146: `10 * 60` seconds, the default `GetConfigVarFromSections`
            // carries, times 1000 at 147.
            blacklist_timeout_ms: 600_000,
            export_map_add_scale: false,
            export_map_add_region_name: false,
            local_v1_map_assets: false,
        }
    }
}

/// `WorldMapModule.OnRegisterCaps` (272) registers this name on every agent's
/// cap set, at the path the pin gives as `"/" + UUID.Random()`. A
/// [`CapTarget::Local`](ferroan_client::CapTarget::Local) grant allocates that
/// path the same way (`crates/ferroan-client/src/caps.rs` 307–314).
pub const MAP_LAYER_CAP: &str = "MapLayer";

/// `GetOSDMapLayerResponse` (301–311) answers one layer and nothing else. The
/// right and top are the fixed 30000 — the comment at 303 ("not sure about
/// this.... 2048 or master 5000 and hack above?") is the pin's own, and the
/// value it leaves is 30000 — and the left and bottom are `OSDMapLayer`'s field
/// initial 0 (`LLSDMapLayer.cs` 35–39).
pub const MAP_LAYER_RIGHT: i32 = 30000;
/// `GetOSDMapLayerResponse` (306).
pub const MAP_LAYER_TOP: i32 = 30000;
/// `new UUID("00000000-0000-1111-9999-000000000006")` (308).
pub const MAP_LAYER_IMAGE: Uuid = Uuid::from_bytes([
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x11, 0x11, 0x99, 0x99, 0x00, 0x00, 0x00, 0x00, 0x00, 0x06,
]);

/// `HttpResponse.DefaultContentType`
/// (`OSHttpServer/HttpResponse.cs` 10). `MapLayerRequest` (284–295) sets only
/// `RawBuffer` and `StatusCode`, so the pin's HTTP layer writes this default
/// beside the body, as it does for every caps answer that names no content type
/// (`crates/ferroan-region/src/object_media.rs` 98–107 and the caps capture
/// manifest beside it).
const DEFAULT_MIME: &str = "text/html;charset=UTF-8";

/// `LLSDHelpers.SerialiseLLSDReply` of the response `MapLayerRequest` (291–294)
/// builds: an `XmlTextWriter` at `Formatting.None` and no XML declaration
/// (`LLSDHelpers.cs` 39–53), `<llsd>` around `SerializeOSDType` of the
/// response.
///
/// `LLSDMapLayerResponse` declares `AgentData` then `LayerData`
/// (`LLSDMapLayerResponse.cs` 33–34) and both are `[LLSDType("MAP")]`, so each
/// writes a `<key>` and then its value (`LLSDHelpers.cs` 89–103) in declaration
/// order; `LayerData` is an `OSDArray`, which writes `<array>` around one
/// serialized element per entry (117–130). Every leaf goes through
/// `LLSD.LLSDWriteOne` (`LLSD.cs` 127, whose `uuid` branch is 165–169): an `int`
/// is `<integer>` holding its
/// text, and a `UUID` is `<uuid>` holding `u.ToString()`, the hyphenated
/// lower-case form. The recorded bytes are what the pin writes, not what this
/// reading predicts.
pub fn map_layer_reply() -> Vec<u8> {
    format!(
        "<llsd><map><key>AgentData</key><map><key>Flags</key><integer>0</integer></map>\
         <key>LayerData</key><array><map><key>Left</key><integer>0</integer>\
         <key>Right</key><integer>{MAP_LAYER_RIGHT}</integer>\
         <key>Top</key><integer>{MAP_LAYER_TOP}</integer>\
         <key>Bottom</key><integer>0</integer>\
         <key>ImageID</key><uuid>{MAP_LAYER_IMAGE}</uuid></map></array></map></llsd>"
    )
    .into_bytes()
}

/// The region's `MapLayer` capability, for the caps chain.
///
/// `MapLayerRequest` (284–295) answers a POST with the one layer and any other
/// method with a 404 and no body. The reply is constant, so the service holds
/// no state and no scene: the pin's module builds `LLSDMapLayerResponse` from
/// `GetOSDMapLayerResponse` alone.
pub fn map_layer_service() -> CapService {
    Arc::new(|exchange| {
        Box::pin(async move {
            if exchange.name != MAP_LAYER_CAP {
                return CapAnswer::miss();
            }
            if exchange.method != "POST" {
                return answer(StatusCode::NOT_FOUND, DEFAULT_MIME, Vec::new());
            }
            answer(StatusCode::OK, DEFAULT_MIME, map_layer_reply())
        })
    })
}

/// `IndexPHPHandler` registers `/index.php` on the default server
/// (`BaseHttpServer.cs` 2286–2294) and dispatches on the `method` query key.
/// `WorldMapModule.AddHandlers` (235) registers one name on it.
pub const INDEX_PHP_PATH: &str = "/index.php";

/// `AddHandlers` (231–233): the registered method name is `regionImage` plus
/// the region id's own text with its dashes removed. `UUID.ToString()` is the
/// hyphenated lower-case form, so the name is `regionImage` followed by 32
/// lower-case hex digits. The linking grid builds the same name to fetch a
/// region's image (`GatekeeperService.cs` 277–279).
pub fn region_image_method(region_id: Uuid) -> String {
    format!("regionImage{}", region_id.simple())
}

/// `IsJpeg` (1242–1245): the first three bytes are a JPEG start-of-image marker
/// and the buffer is longer than three.
fn is_jpeg(data: &[u8]) -> bool {
    data.len() > 3 && data[0] == 0xFF && data[1] == 0xD8 && data[2] == 0xFF
}

/// `OnHTTPGetMapImage` (1152–1237), the one method `AddHandlers` registers.
///
/// The JPEG is read from the region's asset service by
/// `RegionSettings.TerrainImageID` — the `regionsettings` row's `map_tile_ID`
/// column (`PGSQLSimulationData.cs` 1129 and 1682, which is what
/// [`RegionSettings::map_tile_id`](ferroan_scene::settings::RegionSettings)
/// reads) — and cached in `myMapImageJPEG` (72) so a tile is read once. A
/// method other than GET, a zero tile id, and an asset that is missing, empty
/// or not a JPEG are all the 404 (1155–1159, 1172–1176, 1227–1231).
pub struct RegionImage {
    method: String,
    map_tile_id: Uuid,
    assets: Option<AssetClient>,
    /// `myMapImageJPEG`: the one JPEG the module caches. `AddHandlers` (229)
    /// empties it, and an empty buffer is the pin's "not cached".
    cached: Mutex<Option<Vec<u8>>>,
}

impl RegionImage {
    /// `region_id` names the registered method and `map_tile_id` is the stored
    /// tile's asset id, zero when the region's settings row names none.
    pub fn new(region_id: Uuid, map_tile_id: Uuid, assets: Option<AssetClient>) -> Self {
        Self {
            method: region_image_method(region_id),
            map_tile_id,
            assets,
            cached: Mutex::new(None),
        }
    }

    /// The method name this region answers, as registered at 231–235.
    pub fn method(&self) -> &str {
        &self.method
    }

    /// The routes this region puts on the default server: `/index.php`, which
    /// dispatches on the `method` query key.
    pub fn routes(self: &Arc<Self>) -> Router {
        let image = Arc::clone(self);
        let router: Router<Arc<RegionImage>> = Router::new().route(INDEX_PHP_PATH, any(index_php));
        router.with_state(image)
    }

    /// `myMapImageJPEG` read: the one JPEG the module caches, and empty when it
    /// holds none (1164-1165). A synchronous helper because the guard is not
    /// `Send` and this is called from a future the caps and HTTP layers both
    /// require to be.
    fn cached_image(&self) -> Option<Vec<u8>> {
        let guard = self
            .cached
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        match guard.as_ref() {
            Some(jpeg) if !jpeg.is_empty() => Some(jpeg.clone()),
            _ => None,
        }
    }

    /// `myMapImageJPEG` written (1183 and 1200): the fetch is kept, so a later
    /// request is answered without reaching the asset service again.
    fn cache_image(&self, jpeg: Vec<u8>) {
        let mut guard = self
            .cached
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        *guard = Some(jpeg);
    }

    /// One request to the registered method. The verb and the id are tested
    /// before the asset service is reached, as 1155–1159 does.
    async fn serve(&self, name: &str, verb: &axum::http::Method) -> Response {
        if name != self.method {
            return plain(StatusCode::NOT_FOUND);
        }
        // 1155-1159: a method other than GET, or a zero `TerrainImageID`, is
        // the 404. `KeepAlive = false` at 1154 is the pin's connection setting
        // and has no counterpart in Ferroan's listener.
        if *verb != axum::http::Method::GET || self.map_tile_id.is_nil() {
            return plain(StatusCode::NOT_FOUND);
        }
        // 1164-1165 and 1222-1226: the cached JPEG is sent as it is.
        if let Some(jpeg) = self.cached_image() {
            return jpeg_response(jpeg);
        }
        // 1171-1176: `AssetService.Get` answers null for an asset the service
        // does not hold, and an asset with null or empty data is the same 404.
        // A service that cannot be reached throws into the catch at 1211-1216
        // and is the same 404.
        let Some(assets) = &self.assets else {
            return plain(StatusCode::NOT_FOUND);
        };
        let fetched = match assets.get_asset(self.map_tile_id).await {
            Ok(Some(data)) if !data.is_empty() && is_jpeg(&data) => data,
            // A tile the pin would decode from JPEG 2000 and re-encode at
            // quality 95 (1185-1209) is the 404 here: Ferroan has neither
            // CoreJ2K nor Skia, and the row names the stored JPEG.
            // docs/found/Q646.md records the divergence.
            _ => return plain(StatusCode::NOT_FOUND),
        };
        // 1183 and 1200: the JPEG the module keeps.
        self.cache_image(fetched.clone());
        jpeg_response(fetched)
    }
}

/// `IndexPHPHandler.ProcessRequest` (2296–2345), the dispatcher the registered
/// method is reached through.
///
/// The `method` key is read from the query string, truncated at the first comma
/// when one is present after the first character (2321–2323), and looked up
/// among the names the server holds; a missing or blank name, an unregistered
/// name and a request with no query at all are the 404 (2305–2309,
/// 2315–2319, 2325–2329, 2331–2336). Ferroan holds one name.
///
/// Two arms of the dispatcher are not carried and are recorded in
/// [docs/found/Q646.md](../../../docs/found/Q646.md): the redirect to
/// `http://opensimulator.org` when the request carries no query at all
/// (2305–2309) and the redirect to the wiki when `QueryFlags` holds `about`
/// (2310–2314). Both answer a request that never reaches a registered method,
/// and the row names the `regionImage` method only.
async fn index_php(
    State(image): State<Arc<RegionImage>>,
    RawQuery(query): RawQuery,
    request: axum::extract::Request,
) -> Response {
    // A request with no query at all is the pin's redirect to
    // `http://opensimulator.org` (2305-2309); Ferroan answers the 404 an
    // unregistered method answers, and docs/found/Q646.md records it.
    let Some(query) = query else {
        return plain(StatusCode::NOT_FOUND);
    };
    let fields = match ferroan_http::parse_query_string(&query) {
        Ok(fields) => fields,
        // The two bounds a query can cross are the parser's own, and the parser
        // reports the one it crossed before it hands back the `Err`:
        // `parse_query` calls `ferroan_diag::refuse` for `http.query-bytes` at
        // 218-231 and for `http.fields` at 288-301 of
        // `crates/ferroan-http/src/query.rs`, so the hit is counted and the
        // readout names the id whether or not this arm keeps the error. Reporting
        // it a second time here would put two hits on one request, so the arm
        // answers only the 404 the pin's dispatcher answers for a request that
        // reaches no registered method (`BaseHttpServer.cs` 2331-2336). The pin
        // sets no bound of its own on this query string, so the bound is
        // Ferroan's own under AGENTS.md section 6 and not a departure from a pin
        // behaviour. `the_query_bounds_report_once_under_their_own_limit_ids` in
        // `crates/ferroan-region/tests/world_map_endpoints.rs` measures both
        // halves: the id moves exactly once for one refused query, and the field
        // bound is live on this route.
        Err(_) => return plain(StatusCode::NOT_FOUND),
    };
    // A plain query key reads as text. `Field::List` is the `name[]` spelling,
    // whose key the pin's `NameValueCollection` also holds as `method[]` and
    // not as `method`, so it is not this key.
    let Some(ferroan_http::Field::Str(method)) = fields.get("method") else {
        return plain(StatusCode::NOT_FOUND);
    };
    let method = method.clone();
    // 2321-2323: `method.IndexOf(',')` cut at the first comma past the first
    // character. A comma at index 0 leaves the name whole.
    let method = match method.find(',') {
        Some(index) if index > 0 => method[..index].to_owned(),
        _ => method,
    };
    // 2325-2329: a name that is only white space is the 404. The name is then
    // looked up as it stands — `TryGetIndexPHPMethodHandler` (532-537) tests it
    // for white space and reads the dictionary with no trim, and the dictionary
    // is ordinal, so neither side folds case or strips an edge.
    if method.trim().is_empty() {
        return plain(StatusCode::NOT_FOUND);
    }
    // 2331-2336: an unregistered name is the 404, and a handler that throws is
    // the 500 (2341-2344). Ferroan's one handler cannot throw, and it reads no state the
    // request can corrupt, so neither arm is reachable here.
    image.serve(&method, request.method()).await
}

/// 1233–1236: the JPEG, its content type and the 200.
fn jpeg_response(jpeg: Vec<u8>) -> Response {
    (
        StatusCode::OK,
        [(axum::http::header::CONTENT_TYPE, "image/jpeg")],
        jpeg,
    )
        .into_response()
}

/// A bodyless answer. The pin writes `DefaultContentType` beside it, as every
/// status-only answer through `OSHttpResponse` does.
fn plain(status: StatusCode) -> Response {
    (status, [(axum::http::header::CONTENT_TYPE, DEFAULT_MIME)]).into_response()
}

/// One caps answer. `handled` is true because the name matched: an unclaimed
/// name takes the chain's no-handler branch instead.
fn answer(status: StatusCode, content_type: &'static str, body: Vec<u8>) -> CapAnswer {
    CapAnswer {
        handled: true,
        status,
        content_type: content_type.to_owned(),
        body,
        content_range: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `GridServicesConnector.GetRegionRange` catches every exception its call
    /// and its parser throw and answers an empty list (468-473), so a grid
    /// service that refuses the post leaves the world map with an empty range
    /// and its single-cell `NonExistent` answer rather than an error the circuit
    /// could act on. `crate::grid::tests::region_range_reads_the_recorded_envelope`
    /// covers the rows that arrive; this covers the one that does not, through
    /// the trait the worker actually calls.
    #[tokio::test]
    async fn a_grid_service_that_refuses_answers_an_empty_range() {
        let refused = axum::Router::new().fallback(|| async {
            (
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                [(axum::http::header::CONTENT_TYPE, "text/plain")],
                "no grid service here",
            )
        });
        let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", socket.local_addr().unwrap());
        let serving = tokio::spawn(async move { axum::serve(socket, refused).await.unwrap() });
        let blocks = GridMapBlocks {
            grid: GridClient::from_base(&base),
        };
        let rows = blocks.range(Uuid::nil(), 0, 512, 0, 512).await;
        serving.abort();
        assert!(
            rows.is_empty(),
            "a range the grid refuses is empty, as the connector's catch answers"
        );
    }

    /// `GridServicesConnector.GetRegionsByName` catches every exception its
    /// call and its parser throw and answers an empty list (384, 412-417), so
    /// a grid service that refuses the post leaves the name search with zero
    /// matches and the module's closing block alone rather than an error the
    /// worker could act on. `crate::grid::tests::regions_by_name_reads_the_recorded_envelopes`
    /// covers the rows that arrive; this covers the one that does not, through
    /// the trait the worker actually calls.
    #[tokio::test]
    async fn a_grid_service_that_refuses_answers_an_empty_search() {
        let refused = axum::Router::new().fallback(|| async {
            (
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                [(axum::http::header::CONTENT_TYPE, "text/plain")],
                "no grid service here",
            )
        });
        let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", socket.local_addr().unwrap());
        let serving = tokio::spawn(async move { axum::serve(socket, refused).await.unwrap() });
        let names = GridMapNames {
            grid: GridClient::from_base(&base),
        };
        let rows = names.names(Uuid::nil(), "abc", 20).await;
        serving.abort();
        assert!(
            rows.is_empty(),
            "a search the grid refuses is zero matches, as the connector's catch answers"
        );
    }

    /// The same trait answered, with the recorded envelope: the search the
    /// worker asks for is posted as the connector posts it — the scope, the
    /// searched text itself and the 20 — and the rows come back unchanged for
    /// `MapBlockFromGridRegion` to copy. The form is compared and not only the
    /// rows, because the six characters the module's original-name test looks
    /// for (MapSearchModule.cs 118) travel through the form as themselves or
    /// as their escapes, and a port that normalized the text before posting it
    /// would answer a different search than the pin's.
    #[tokio::test]
    async fn a_recorded_search_is_posted_and_answered_through_the_trait() {
        use std::sync::{Arc, Mutex};
        let fixture: serde_json::Value =
            serde_json::from_str(include_str!("../../../fixtures/world-map/search.json")).unwrap();
        let entry = fixture["envelopes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|entry| entry["id"].as_str() == Some("three-regions"))
            .expect("the three-regions envelope");
        let request = entry["request"].as_object().expect("the form posted");
        let xml = entry["xml"].as_str().expect("the reply").to_owned();
        let posted = Arc::new(Mutex::new(Vec::<String>::new()));
        let seen = Arc::clone(&posted);
        let app = axum::Router::new().fallback(move |body: String| {
            seen.lock().unwrap().push(body);
            let xml = xml.clone();
            async move {
                (
                    axum::http::StatusCode::OK,
                    [(axum::http::header::CONTENT_TYPE, "application/xml")],
                    xml,
                )
            }
        });
        let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", socket.local_addr().unwrap());
        let serving = tokio::spawn(async move { axum::serve(socket, app).await.unwrap() });
        let names = GridMapNames {
            grid: GridClient::from_base(&base),
        };
        let rows = names
            .names(
                Uuid::parse_str(request["SCOPEID"].as_str().expect("scope")).expect("a uuid"),
                request["NAME"].as_str().expect("name"),
                request["MAX"]
                    .as_str()
                    .expect("max")
                    .parse::<usize>()
                    .expect("a usize"),
            )
            .await;
        serving.abort();

        let want: Vec<MapBlockRow> = entry["regions"]
            .as_array()
            .expect("regions")
            .iter()
            .map(|region| MapBlockRow {
                region_name: region["region_name"].as_str().expect("name").to_owned(),
                loc_x: region["loc_x"].as_i64().expect("locX") as i32,
                loc_y: region["loc_y"].as_i64().expect("locY") as i32,
                size_x: region["size_x"].as_i64().expect("sizeX") as i32,
                size_y: region["size_y"].as_i64().expect("sizeY") as i32,
                access: region["access"].as_u64().expect("access") as u8,
                terrain_image: Uuid::parse_str(region["terrain_image"].as_str().expect("terrain"))
                    .expect("a uuid"),
                parcel_image: Uuid::parse_str(region["parcel_image"].as_str().expect("parcel"))
                    .expect("a uuid"),
            })
            .collect();
        assert_eq!(rows.len(), want.len(), "the rows that came back");
        assert_eq!(
            rows,
            want,
            "{}",
            entry["note"].as_str().unwrap_or("the recorded rows")
        );
        let posted = posted.lock().unwrap().clone();
        assert_eq!(posted.len(), 1, "one post for one search");
        assert_eq!(
            posted[0],
            entry["query"].as_str().expect("the recorded query"),
            "the form posted"
        );
    }

    /// The same trait answered, with the recorded envelope: the rectangle the
    /// worker asks for is posted as the pin posts it, and the rows come back
    /// unchanged for `MapBlockFromGridRegion` to copy. The form is compared and
    /// not only the rows, because `RequestMapBlocks` takes
    /// `(minX, minY, maxX, maxY)` (WorldMapModule.cs 911) and passes
    /// `(xmin, xmax, ymin, ymax)` to `GetRegionRange` (1059-1063), whose own
    /// parameters are a different order again: a transposition asks for a
    /// rectangle turned 90 degrees, which a square map hides.
    #[tokio::test]
    async fn a_recorded_range_is_posted_and_answered_through_the_trait() {
        use std::sync::{Arc, Mutex};
        let fixture: serde_json::Value =
            serde_json::from_str(include_str!("../../../fixtures/world-map/blocks.json")).unwrap();
        let entry = fixture["envelopes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|entry| {
                entry["query"].is_string()
                    && entry["regions"]
                        .as_array()
                        .is_some_and(|rows| rows.len() == 3)
            })
            .expect("a recorded envelope with three regions");
        let request = entry["request"].as_object().expect("the form posted");
        let number = |key: &str| {
            request[key]
                .as_str()
                .unwrap_or_else(|| panic!("{key} is a string"))
                .parse::<i32>()
                .unwrap_or_else(|error| panic!("{key} is an i32: {error}"))
        };
        let xml = entry["xml"].as_str().expect("the reply").to_owned();
        let posted = Arc::new(Mutex::new(Vec::<String>::new()));
        let seen = Arc::clone(&posted);
        let app = axum::Router::new().fallback(move |body: String| {
            seen.lock().unwrap().push(body);
            let xml = xml.clone();
            async move {
                (
                    axum::http::StatusCode::OK,
                    [(axum::http::header::CONTENT_TYPE, "application/xml")],
                    xml,
                )
            }
        });
        let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", socket.local_addr().unwrap());
        let serving = tokio::spawn(async move { axum::serve(socket, app).await.unwrap() });
        let blocks = GridMapBlocks {
            grid: GridClient::from_base(&base),
        };
        let rows = blocks
            .range(
                Uuid::parse_str(request["SCOPEID"].as_str().expect("scope")).expect("a uuid"),
                number("XMIN"),
                number("XMAX"),
                number("YMIN"),
                number("YMAX"),
            )
            .await;
        serving.abort();

        let want: Vec<MapBlockRow> = entry["regions"]
            .as_array()
            .expect("regions")
            .iter()
            .map(|region| MapBlockRow {
                region_name: region["region_name"].as_str().expect("name").to_owned(),
                loc_x: region["loc_x"].as_i64().expect("locX") as i32,
                loc_y: region["loc_y"].as_i64().expect("locY") as i32,
                size_x: region["size_x"].as_i64().expect("sizeX") as i32,
                size_y: region["size_y"].as_i64().expect("sizeY") as i32,
                access: region["access"].as_u64().expect("access") as u8,
                terrain_image: Uuid::parse_str(region["terrain_image"].as_str().expect("terrain"))
                    .expect("a uuid"),
                parcel_image: Uuid::parse_str(region["parcel_image"].as_str().expect("parcel"))
                    .expect("a uuid"),
            })
            .collect();
        assert_eq!(rows.len(), want.len(), "the rows that came back");
        assert_eq!(
            rows,
            want,
            "{}",
            entry["note"].as_str().unwrap_or("the recorded rows")
        );
        let posted = posted.lock().unwrap().clone();
        assert_eq!(posted.len(), 1, "one post for one range");
        assert_eq!(
            posted[0],
            entry["query"].as_str().expect("the recorded query"),
            "the form posted"
        );
    }
}
