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
// Ported to Rust for Ferroan from:
//   Source/OpenSim.Region.CoreModules/World/Land/LandManagementModule.cs (RemoteParcelRequest, 2212-2291; the remote branches 2233-2258 and 2268-2274)
//   Source/OpenSim.Framework.Servers.HttpServer/SimpleOSDMapHandler.cs (Handle, 88-133)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The `RemoteParcelRequest` cap: resolve a viewer point to a `parcel_id`.
//!
//! `LandManagementModule.EventManagerOnRegisterCaps` registers the cap as a
//! POST `SimpleOSDMapHandler` (`LandManagementModule.cs` 2085). The handler
//! reads a `location` array and an optional `region_handle` OSDBinary or
//! `region_id` OSDUUID, and answers `{"parcel_id": …}` through
//! `LLSDxmlEncode2` (`LandManagementModule.cs` 2286-2290). A thrown exception,
//! a body that is not an LLSD map, or a `location` array too short for its
//! `olist[0]`/`olist[1]` reads answer HTTP 400; `SimpleOSDMapHandler.Handle`
//! answers 404 to any other method.
//!
//! Q701a ported the local branches; Q701c adds this cap's two remote ones. A
//! `region_handle` equal to this region's handle, or a `region_id` equal to
//! this region's id, resolves the clipped lookup at the point: the parcel's
//! `LandData.FakeID` when one is there, or `Util.BuildFakeParcelID` for the
//! missing-parcel synthetic id. A remote handle asks the grid
//! `GetRegionByPosition` at the handle's world point (`LandManagementModule.cs`
//! 2233-2258) and adjusts, clamps and packs what it finds; a remote id asks
//! `GetRegionByUUID` (2268-2274) and packs the answered region's handle with
//! the request point as sent. A region the grid does not answer, and a failed
//! read alike, leave the id zero at HTTP 200: the connector catches every
//! request exception and answers null (`GridServicesConnector.cs` 243-248,
//! 286-290), and the handler falls back to the zero id it started with (2214).
//!
//! The `ClientOnParcelInfoRequest` remote legs — `ILandService.GetLandData`
//! (2331) and `GetRegionByHandle` (2355) — belong to Q701b's handler, not this
//! cap's, and the land-service connector row is not queued; Q701b caches the
//! null the stock connector answers there (docs/found/Q701b.md).

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use axum::http::StatusCode;
use ferroan_client::{CapAnswer, CapExchange, CapService};
use ferroan_llsd::{Llsd, from_xml};
use ferroan_scene::TerrainFrame;
use ferroan_scene::land_id::{
    build_fake_parcel_id, bytes_to_u64_big, region_handle_to_world_loc, uints_to_long,
};
use ferroan_scene::parcels::ParcelMap;
use uuid::Uuid;

use crate::grid::{GridClient, GridError, LocatedRegion};

/// The two grid reads this cap's remote branches make:
/// `GridServicesConnector.GetRegionByPosition` (GridServicesConnector.cs
/// 257-291) for a remote `region_handle`, and `GetRegionByUUID` (219-249) for
/// a remote `region_id`. [`GridClient`] implements them over the pinned
/// connector's wire forms; a test answers from a stub or a local server.
///
/// A read that fails is `Err`: the connector catches every request exception
/// and answers null (243-248, 286-290), and the branch answers the zero id for
/// `Err` the way C# answers it for null. A region the grid does not name is
/// `Ok(None)`, the connector's null too.
pub trait RemoteParcelGrid: Send + Sync {
    /// `GetRegionByPosition`: the region at the world point, or `None`.
    fn region_by_position(
        &self,
        scope: Uuid,
        x: i32,
        y: i32,
    ) -> Pin<Box<dyn Future<Output = Result<Option<LocatedRegion>, GridError>> + Send + '_>>;

    /// `GetRegionByUUID`: the region's handle — `GridRegion.RegionHandle`,
    /// `UIntsToLong` over its two loc cells (`IGridService.cs` 496-499), which
    /// the reply's `locX`/`locY` carry — or `None`.
    fn region_handle_by_uuid(
        &self,
        scope: Uuid,
        region_id: Uuid,
    ) -> Pin<Box<dyn Future<Output = Result<Option<u64>, GridError>> + Send + '_>>;
}

impl RemoteParcelGrid for GridClient {
    fn region_by_position(
        &self,
        scope: Uuid,
        x: i32,
        y: i32,
    ) -> Pin<Box<dyn Future<Output = Result<Option<LocatedRegion>, GridError>> + Send + '_>> {
        Box::pin(GridClient::region_by_position(self, scope, x, y))
    }

    fn region_handle_by_uuid(
        &self,
        scope: Uuid,
        region_id: Uuid,
    ) -> Pin<Box<dyn Future<Output = Result<Option<u64>, GridError>> + Send + '_>> {
        Box::pin(GridClient::region_handle_by_uuid(self, scope, region_id))
    }
}

/// The cap name `EventManagerOnRegisterCaps` registers.
const CAP_NAME: &str = "RemoteParcelRequest";
/// `HttpResponse.DefaultContentType` (`OSHttpServer/HttpResponse.cs` 10).
/// `RemoteParcelRequest` sets no content type, so every answer carries it.
const DEFAULT_MIME: &str = "text/html;charset=UTF-8";

/// Resolves one region's `RemoteParcelRequest` cap.
pub struct ParcelIdCaps {
    /// The region frame, for its parcel map. `None` before the frame is up, or
    /// for a region with no parcel map: the clipped lookup then finds nothing
    /// and every local point answers the synthetic id.
    frame: Option<Arc<TerrainFrame>>,
    /// `RegionInfo.RegionHandle`, as `RegionConfig::handle` packs it.
    region_handle: u64,
    /// `RegionInfo.RegionID`, as `RegionConfig::id` carries it.
    region_id: Uuid,
    /// `RegionInfo.ScopeID`, the scope the remote branches' grid reads carry
    /// (`LandManagementModule.cs` 2219).
    scope_id: Uuid,
    /// The grid the remote branches ask. The config requires a grid server URI
    /// (`RegionConfig` 644-645), so the pin's "no `IGridService` module" throw
    /// (`Scene.cs` 654-668, whose catch answers the 400) has no state here:
    /// every request has a grid to ask, and a grid that cannot answer is the
    /// connector's null.
    grid: Arc<dyn RemoteParcelGrid>,
}

impl ParcelIdCaps {
    pub fn new(
        frame: Option<Arc<TerrainFrame>>,
        region_handle: u64,
        region_id: Uuid,
        scope_id: Uuid,
        grid: Arc<dyn RemoteParcelGrid>,
    ) -> Self {
        Self {
            frame,
            region_handle,
            region_id,
            scope_id,
            grid,
        }
    }

    pub fn service(self: &Arc<Self>) -> CapService {
        let this = Arc::clone(self);
        Arc::new(move |exchange| {
            let this = Arc::clone(&this);
            Box::pin(async move { this.handle(exchange).await })
        })
    }

    async fn handle(&self, exchange: CapExchange) -> CapAnswer {
        if exchange.name != CAP_NAME {
            return CapAnswer::miss();
        }
        // SimpleOSDMapHandler.Handle answers 404 to a method other than POST.
        if exchange.method != "POST" {
            return status(StatusCode::NOT_FOUND, Vec::new());
        }
        // The body must deserialize to an OSDMap; a failure or a non-map
        // answer is the handler's 400.
        let Ok(parsed) = from_xml(&exchange.body) else {
            return status(StatusCode::BAD_REQUEST, Vec::new());
        };
        if !matches!(parsed, Llsd::Map(_)) {
            return status(StatusCode::BAD_REQUEST, Vec::new());
        }
        let map = self.frame.as_deref().and_then(TerrainFrame::parcels);
        match resolve(
            map,
            self.region_handle,
            self.region_id,
            self.scope_id,
            self.grid.as_ref(),
            &parsed,
        )
        .await
        {
            Outcome::BadRequest => status(StatusCode::BAD_REQUEST, Vec::new()),
            Outcome::Reply(parcel_id) => status(StatusCode::OK, parcel_id_reply(parcel_id)),
        }
    }
}

/// What a resolved request answers: a parcel id, or the cap's 400.
enum Outcome {
    Reply(Uuid),
    BadRequest,
}

/// `RemoteParcelRequest`'s body, `LandManagementModule.cs` 2212-2291.
async fn resolve(
    map: Option<&ParcelMap>,
    region_handle: u64,
    region_id: Uuid,
    scope_id: Uuid,
    grid: &dyn RemoteParcelGrid,
    body: &Llsd,
) -> Outcome {
    // A missing `location`, or one that is not an array, leaves the id zero:
    // the C# `if (... tmp is OSDArray olist)` simply does not run.
    let Llsd::Array(items) = body.get("location") else {
        return Outcome::Reply(Uuid::nil());
    };
    // `olist[0]` and `olist[1]` throw IndexOutOfRange on a short array, which
    // the handler's catch turns into a 400.
    if items.len() < 2 {
        return Outcome::BadRequest;
    }
    let x = items[0].as_f64() as u32;
    let y = items[1].as_f64() as u32;

    // region_handle is tried first; region_id only when it is not a binary.
    if let Llsd::Binary(handle) = body.get("region_handle") {
        let requested = bytes_to_u64_big(handle);
        if requested == region_handle {
            return Outcome::Reply(local(map, region_handle, x, y));
        }
        return Outcome::Reply(
            remote_by_handle(map, region_handle, requested, scope_id, grid, x, y).await,
        );
    }
    if let Llsd::Uuid(requested) = body.get("region_id") {
        if *requested == region_id {
            return Outcome::Reply(local(map, region_handle, x, y));
        }
        return Outcome::Reply(remote_by_uuid(scope_id, grid, *requested, x, y).await);
    }
    // Neither region named: the C# leaves the id zero.
    Outcome::Reply(Uuid::nil())
}

/// The remote `region_handle` branch, `LandManagementModule.cs` 2233-2258:
/// the requested handle's world point (2235, `Util.RegionHandleToWorldLoc`),
/// the `GetRegionByPosition` lookup at it (2236, cast to the connector's
/// `int` argument), the answered region's loc off the world point
/// (2239-2240), the request point on (2241-2242), and the pair reset to the
/// request point when either axis reaches the region's size (2243-2247). The
/// C# uint arithmetic is unchecked, so the subtract and the add wrap: a
/// checked port panics where the pin wraps, and a saturating one differs on
/// the oracle's R4 case, where the wrapped sum lands under the size and no
/// clamp runs.
///
/// The grid's answer decides the id. The region's own handle —
/// `GridRegion.RegionHandle`, `UIntsToLong` over its loc cells
/// (`IGridService.cs` 496-499), computed from the reply and not a reply field
/// — packs the adjusted point when the grid names another region
/// (2253-2256); the clipped lookup at the adjusted point runs when the grid
/// names this one back (2248-2252); and the zero id answers a region the grid
/// does not name — the connector's null (`GridServicesConnector.cs` 248, 290)
/// — and a failed read alike, whose catch (243-246, 286-289) answers the same
/// null.
#[allow(clippy::too_many_arguments)]
async fn remote_by_handle(
    map: Option<&ParcelMap>,
    my_handle: u64,
    requested: u64,
    scope_id: Uuid,
    grid: &dyn RemoteParcelGrid,
    x: u32,
    y: u32,
) -> Uuid {
    let (world_x, world_y) = region_handle_to_world_loc(requested);
    // 2236 casts the world point to the connector's int argument; the cast
    // wraps a high half above 2^31 the way `(int)wx` does.
    let info = match grid
        .region_by_position(scope_id, world_x as i32, world_y as i32)
        .await
    {
        Ok(info) => info,
        // The connector's catch answers null on a failed request: the zero id.
        Err(_) => return Uuid::nil(),
    };
    let Some(info) = info else {
        // The grid named no region: the connector's null, the zero id the
        // handler started with at 2214.
        return Uuid::nil();
    };
    // 2239-2247 under C#'s unchecked uint arithmetic. The size comparison
    // reads uint against GridRegion's int sizes, which C# widens to long —
    // the same order as this unsigned one for the non-negative sizes the
    // grid's reader admits (docs/found/Q701c.md).
    let mut ax = world_x.wrapping_sub(info.loc_x);
    let mut ay = world_y.wrapping_sub(info.loc_y);
    ax = ax.wrapping_add(x);
    ay = ay.wrapping_add(y);
    if ax >= info.size_x || ay >= info.size_y {
        ax = x;
        ay = y;
    }
    let info_handle = uints_to_long(info.loc_x, info.loc_y);
    if info_handle == my_handle {
        // 2248-2252: the grid named this region back; the clipped lookup at
        // the adjusted point, as the local branch runs it.
        local(map, my_handle, ax, ay)
    } else {
        // 2253-2256.
        build_fake_parcel_id(info_handle, ax, ay)
    }
}

/// The remote `region_id` branch, `LandManagementModule.cs` 2268-2274: the
/// `GetRegionByUUID` lookup at the requested id (2271) and the synthetic id
/// over the answered region's handle and the request point as sent (2272).
/// This branch has no adjustment and no clamp. A grid miss, and a failed read
/// alike — the connector's null (`GridServicesConnector.cs` 243-248) — leave
/// the zero id.
async fn remote_by_uuid(
    scope_id: Uuid,
    grid: &dyn RemoteParcelGrid,
    requested: Uuid,
    x: u32,
    y: u32,
) -> Uuid {
    match grid.region_handle_by_uuid(scope_id, requested).await {
        Ok(Some(handle)) => build_fake_parcel_id(handle, x, y),
        Ok(None) | Err(_) => Uuid::nil(),
    }
}

/// The local point: the parcel's fake id where the clipped lookup finds one,
/// the synthetic id where it does not.
fn local(map: Option<&ParcelMap>, region_handle: u64, x: u32, y: u32) -> Uuid {
    let Some(map) = map else {
        return build_fake_parcel_id(region_handle, x, y);
    };
    match map.at_metres_clipped(x as f32, y as f32) {
        Some(parcel) => map
            .parcel_fake_id(region_handle, parcel.local_id)
            .unwrap_or_else(|| build_fake_parcel_id(region_handle, x, y)),
        None => build_fake_parcel_id(region_handle, x, y),
    }
}

/// `LLSDxmlEncode2`'s reply, `LandManagementModule.cs` 2286-2290 over
/// `LLSDxmlEncode.AddElem(string, UUID)` (`LLSDxmlEncode.cs` 656-670): a map
/// with one `parcel_id` key. The zero id is a self-closing `<uuid />`; the
/// probe in `tools/parcel-id-oracle` confirms both forms byte for byte.
fn parcel_id_reply(parcel_id: Uuid) -> Vec<u8> {
    let mut out = String::with_capacity(72);
    out.push_str("<llsd><map><key>parcel_id</key>");
    if parcel_id.is_nil() {
        out.push_str("<uuid />");
    } else {
        out.push_str("<uuid>");
        out.push_str(&parcel_id.to_string());
        out.push_str("</uuid>");
    }
    out.push_str("</map></llsd>");
    out.into_bytes()
}

fn status(status: StatusCode, body: Vec<u8>) -> CapAnswer {
    CapAnswer {
        handled: true,
        status,
        content_type: DEFAULT_MIME.to_owned(),
        body,
        content_range: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroan_client::{CapGrantSet, CapTarget, CapsRegistry};
    use ferroan_llsd::to_xml;
    use ferroan_scene::parcels::test_parcel_cover;

    // 0x0001000000010000 = (256*256 << 32) | (256*256), the handle the probe
    // and tools/parcel-id-oracle use.
    const HANDLE: u64 = 281474976776192;
    const REGION: Uuid = uuid::uuid!("11111111-1111-1111-1111-111111111111");
    const OTHER: Uuid = uuid::uuid!("22222222-2222-2222-2222-222222222222");
    /// `RegionInfo.ScopeID`, the scope the remote branches' reads carry.
    const SCOPE: Uuid = uuid::uuid!("33333333-3333-3333-3333-333333333333");

    /// One grid row a stub answers: the four cells the remote branches read.
    fn located(loc_x: u32, loc_y: u32) -> LocatedRegion {
        LocatedRegion {
            region_id: Uuid::from_u128(7),
            name: "Stub".to_owned(),
            loc_x,
            loc_y,
            size_x: 256,
            size_y: 256,
            server_uri: String::new(),
            endpoint: "127.0.0.1:9100".parse().expect("the literal address"),
        }
    }

    /// The grid's "no such region": both reads answer `None`, so every remote
    /// branch takes the connector-null path and the cap answers the zero id —
    /// the shape Q701a's tests ran against before the branches existed.
    struct NoGrid;

    impl RemoteParcelGrid for NoGrid {
        fn region_by_position(
            &self,
            _scope: Uuid,
            _x: i32,
            _y: i32,
        ) -> Pin<Box<dyn Future<Output = Result<Option<LocatedRegion>, GridError>> + Send + '_>>
        {
            Box::pin(std::future::ready(Ok(None)))
        }

        fn region_handle_by_uuid(
            &self,
            _scope: Uuid,
            _region_id: Uuid,
        ) -> Pin<Box<dyn Future<Output = Result<Option<u64>, GridError>> + Send + '_>> {
            Box::pin(std::future::ready(Ok(None)))
        }
    }

    /// A stub grid answering the recorded cases: the position row, the id
    /// branch's handle, and the calls each read recorded, so a test asserts
    /// the lookup the branch made and not only the id it answered. `fail`
    /// turns both reads into the transport error the connector's catch
    /// swallows. The calls live in a shared `Arc` the test clones before the
    /// stub moves into the cap, so the recording outlives the borrow.
    struct StubGrid {
        position: Option<LocatedRegion>,
        handle: Option<u64>,
        fail: bool,
        calls: Arc<std::sync::Mutex<Vec<String>>>,
    }

    impl StubGrid {
        fn new(position: Option<LocatedRegion>, handle: Option<u64>) -> Self {
            Self {
                position,
                handle,
                fail: false,
                calls: Arc::new(std::sync::Mutex::new(Vec::new())),
            }
        }

        fn failing() -> Self {
            Self {
                position: None,
                handle: None,
                fail: true,
                calls: Arc::new(std::sync::Mutex::new(Vec::new())),
            }
        }
    }

    impl RemoteParcelGrid for StubGrid {
        fn region_by_position(
            &self,
            scope: Uuid,
            x: i32,
            y: i32,
        ) -> Pin<Box<dyn Future<Output = Result<Option<LocatedRegion>, GridError>> + Send + '_>>
        {
            self.calls
                .lock()
                .expect("the test's own mutex")
                .push(format!("position {scope} {x} {y}"));
            let result = if self.fail {
                Err(GridError::InvalidReply)
            } else {
                Ok(self.position.clone())
            };
            Box::pin(std::future::ready(result))
        }

        fn region_handle_by_uuid(
            &self,
            scope: Uuid,
            region_id: Uuid,
        ) -> Pin<Box<dyn Future<Output = Result<Option<u64>, GridError>> + Send + '_>> {
            self.calls
                .lock()
                .expect("the test's own mutex")
                .push(format!("uuid {scope} {region_id}"));
            let result = if self.fail {
                Err(GridError::InvalidReply)
            } else {
                Ok(self.handle)
            };
            Box::pin(std::future::ready(result))
        }
    }

    /// The calls one stub recorded, in order.
    fn recorded(calls: &Arc<std::sync::Mutex<Vec<String>>>) -> Vec<String> {
        calls.lock().expect("the test's own mutex").clone()
    }

    fn body_handle(x: f64, y: f64, handle: u64) -> Llsd {
        let mut body = Llsd::new_map();
        let mut loc = Llsd::new_array();
        loc.push(Llsd::Real(x));
        loc.push(Llsd::Real(y));
        body.insert("location", loc);
        body.insert("region_handle", Llsd::Binary(handle.to_be_bytes().to_vec()));
        body
    }

    fn body_region_id(x: f64, y: f64, region: Uuid) -> Llsd {
        let mut body = Llsd::new_map();
        let mut loc = Llsd::new_array();
        loc.push(Llsd::Real(x));
        loc.push(Llsd::Real(y));
        body.insert("location", loc);
        body.insert("region_id", Llsd::Uuid(region));
        body
    }

    #[test]
    fn reply_matches_the_pinned_llsdxmlencode2() {
        // tools/parcel-id-oracle "reply" lines, runtime 10.0.15.
        assert_eq!(
            parcel_id_reply(build_fake_parcel_id(HANDLE, 4, 8)),
            b"<llsd><map><key>parcel_id</key><uuid>00000100-0000-0100-0400-000008000000</uuid></map></llsd>"
        );
        assert_eq!(
            parcel_id_reply(Uuid::nil()),
            b"<llsd><map><key>parcel_id</key><uuid /></map></llsd>"
        );
    }

    #[tokio::test]
    async fn a_local_handle_resolves_the_parcels_fake_id() {
        // One parcel covers the whole 256 m region, so its last cell is (63,63)
        // and its fake id packs 63*4 = 252 on each axis.
        let map = test_parcel_cover(Uuid::from_u128(7), 0);
        let body = body_handle(4.0, 8.0, HANDLE);
        match resolve(Some(&map), HANDLE, REGION, SCOPE, &NoGrid, &body).await {
            // fixtures/parcel-id/cases.txt: handle 281474976776192, x=252, y=252.
            Outcome::Reply(id) => assert_eq!(
                id.to_string(),
                "00000100-0000-0100-fc00-0000fc000000",
                "the clipped point finds parcel 1 and answers its fake id"
            ),
            Outcome::BadRequest => panic!("a local handle is not a bad request"),
        }
    }

    #[tokio::test]
    async fn a_local_id_resolves_too() {
        let map = test_parcel_cover(Uuid::from_u128(7), 0);
        let body = body_region_id(4.0, 8.0, REGION);
        // fixtures/parcel-id/cases.txt: handle 281474976776192, x=252, y=252.
        assert!(matches!(
            resolve(Some(&map), HANDLE, REGION, SCOPE, &NoGrid, &body).await,
            Outcome::Reply(id) if id.to_string() == "00000100-0000-0100-fc00-0000fc000000"
        ));
    }

    #[tokio::test]
    async fn a_missing_parcel_answers_the_synthetic_id() {
        // No parcel map: the clipped lookup finds nothing, so the point itself
        // is packed into the synthetic id.
        let body = body_handle(4.0, 8.0, HANDLE);
        // fixtures/parcel-id/cases.txt: handle 281474976776192, x=4, y=8.
        assert!(matches!(
            resolve(None, HANDLE, REGION, SCOPE, &NoGrid, &body).await,
            Outcome::Reply(id) if id.to_string() == "00000100-0000-0100-0400-000008000000"
        ));
    }

    #[tokio::test]
    async fn a_remote_handle_or_id_answers_the_zero_id_when_the_grid_names_no_region() {
        // Q701c's branches ask the grid; a grid that names no region is the
        // connector's null, and the cap answers the zero id — the shape Q701a
        // ran against before the branches existed. The hits are
        // `the_remote_handle_branch_resolves_the_recorded_case` and below.
        let map = test_parcel_cover(Uuid::from_u128(7), 0);
        let remote_handle = body_handle(4.0, 8.0, HANDLE ^ 0xdead);
        assert!(matches!(
            resolve(Some(&map), HANDLE, REGION, SCOPE, &NoGrid, &remote_handle).await,
            Outcome::Reply(id) if id.is_nil()
        ));
        let remote_id = body_region_id(4.0, 8.0, OTHER);
        assert!(matches!(
            resolve(Some(&map), HANDLE, REGION, SCOPE, &NoGrid, &remote_id).await,
            Outcome::Reply(id) if id.is_nil()
        ));
    }

    #[tokio::test]
    async fn a_point_without_a_region_or_a_short_array() {
        let map = test_parcel_cover(Uuid::from_u128(7), 0);
        // No region_handle and no region_id: the C# leaves the id zero.
        let mut bare = Llsd::new_map();
        let mut loc = Llsd::new_array();
        loc.push(Llsd::Real(4.0));
        loc.push(Llsd::Real(8.0));
        bare.insert("location", loc);
        assert!(matches!(
            resolve(Some(&map), HANDLE, REGION, SCOPE, &NoGrid, &bare).await,
            Outcome::Reply(id) if id.is_nil()
        ));
        // A location that is not an array leaves the id zero too.
        let mut not_array = Llsd::new_map();
        not_array.insert("location", Llsd::Real(4.0));
        assert!(matches!(
            resolve(Some(&map), HANDLE, REGION, SCOPE, &NoGrid, &not_array).await,
            Outcome::Reply(id) if id.is_nil()
        ));
        // A two-element floor: one element is the IndexOutOfRange 400.
        let mut short = Llsd::new_map();
        let mut loc = Llsd::new_array();
        loc.push(Llsd::Real(4.0));
        short.insert("location", loc);
        assert!(matches!(
            resolve(Some(&map), HANDLE, REGION, SCOPE, &NoGrid, &short).await,
            Outcome::BadRequest
        ));
    }

    /// A `region_handle` that is not an OSDBinary, or a `region_id` that is not
    /// an OSDUUID, is not an error. The pin reads each behind a type test —
    /// `LandManagementModule.cs` 2223 `args.TryGetValue("region_handle", out
    /// tmp) && tmp is OSDBinary` and 2260 `else if (args.TryGetValue("region_id",
    /// out tmp) && tmp is OSDUUID)` — so the `(byte[])tmp` cast at 2227 and the
    /// `AsUUID()` at 2262 never see a wrong-typed element and nothing throws. A
    /// wrong-typed handle falls through to the `region_id` branch, and a body
    /// that matches neither leaves `parcelID` at `new()`: HTTP 200 with the zero
    /// id. Answering 400 here would diverge from the reference.
    #[tokio::test]
    async fn a_wrong_typed_region_element_falls_through_to_the_zero_id() {
        let map = test_parcel_cover(Uuid::from_u128(7), 0);
        let point_with = |key: &str, value: Llsd| {
            let mut body = Llsd::new_map();
            let mut loc = Llsd::new_array();
            loc.push(Llsd::Real(4.0));
            loc.push(Llsd::Real(8.0));
            body.insert("location", loc);
            body.insert(key, value);
            body
        };

        // A wrong-typed handle and no region id: the zero id, not a 400.
        assert!(matches!(
            resolve(
                Some(&map),
                HANDLE,
                REGION,
                SCOPE,
                &NoGrid,
                &point_with("region_handle", Llsd::String("not a binary".to_owned()))
            )
            .await,
            Outcome::Reply(id) if id.is_nil()
        ));
        // A wrong-typed region id answers the zero id too.
        assert!(matches!(
            resolve(
                Some(&map),
                HANDLE,
                REGION,
                SCOPE,
                &NoGrid,
                &point_with("region_id", Llsd::String("not a uuid".to_owned()))
            )
            .await,
            Outcome::Reply(id) if id.is_nil()
        ));
        // The fall-through still reaches `region_id`: a wrong-typed handle
        // beside this region's id resolves the point, so a port that answered
        // the zero id on sight of the wrong type fails here.
        let mut both = point_with("region_handle", Llsd::String("not a binary".to_owned()));
        both.insert("region_id", Llsd::Uuid(REGION));
        assert!(matches!(
            resolve(Some(&map), HANDLE, REGION, SCOPE, &NoGrid, &both).await,
            Outcome::Reply(id) if !id.is_nil()
        ));
    }

    #[test]
    fn clipped_lookup_differs_from_the_truncating_one() {
        // x = 256 is one metre past a 256 m region. at_metres (the truncating
        // GetLandObject) refuses it; at_metres_clipped rounds and clamps into
        // the last cell, so the cap still finds the parcel.
        let map = test_parcel_cover(Uuid::from_u128(7), 0);
        assert!(map.at_metres(256.0, 0.0).is_none());
        assert!(map.at_metres_clipped(256.0, 0.0).is_some());
        // -1 clamps to the first cell rather than being refused.
        assert!(map.at_metres(-1.0, 0.0).is_none());
        assert!(map.at_metres_clipped(-1.0, 0.0).is_some());
    }

    fn caps(frame: Option<Arc<TerrainFrame>>) -> ParcelIdCaps {
        ParcelIdCaps::new(frame, HANDLE, REGION, SCOPE, Arc::new(NoGrid))
    }

    /// The cap wired to one stub grid, for the remote-branch tests. The caller
    /// keeps the `Arc` so it can read the calls the stub recorded.
    fn capped_with(grid: Arc<StubGrid>) -> ParcelIdCaps {
        ParcelIdCaps::new(None, HANDLE, REGION, SCOPE, grid)
    }

    fn exchange(method: &str, body: Vec<u8>) -> CapExchange {
        CapExchange {
            name: CAP_NAME.to_owned(),
            path: "/CAPS/x0000/".to_owned(),
            method: method.to_owned(),
            query: String::new(),
            range: None,
            body,
            agent_id: Uuid::from_u128(9),
            peer: None,
        }
    }

    #[tokio::test]
    async fn the_handler_answers_a_local_post_and_refuses_the_rest() {
        // frame None: the map is absent, so a local point is the synthetic id.
        let caps = caps(None);
        let body = to_xml(&body_region_id(4.0, 8.0, REGION));
        let answer = caps.handle(exchange("POST", body)).await;
        assert!(answer.handled);
        assert_eq!(answer.status, StatusCode::OK);
        assert_eq!(answer.content_type, DEFAULT_MIME);
        // fixtures/parcel-id/cases.txt reply lines: handle 281474976776192,
        // x=4, y=8; and the zero id as a self-closing uuid.
        assert_eq!(
            answer.body,
            b"<llsd><map><key>parcel_id</key><uuid>00000100-0000-0100-0400-000008000000</uuid></map></llsd>"
        );

        // A remote id answers the zero id with a self-closing uuid. The grid
        // here is NoGrid, so the remote branch's lookup names no region.
        let answer = caps
            .handle(exchange("POST", to_xml(&body_region_id(4.0, 8.0, OTHER))))
            .await;
        assert_eq!(answer.status, StatusCode::OK);
        assert_eq!(
            answer.body,
            b"<llsd><map><key>parcel_id</key><uuid /></map></llsd>"
        );

        // Another method is the SimpleOSDMapHandler 404.
        let answer = caps
            .handle(exchange("GET", to_xml(&body_region_id(4.0, 8.0, REGION))))
            .await;
        assert_eq!(answer.status, StatusCode::NOT_FOUND);

        // A body that is not an LLSD map is the 400.
        let answer = caps
            .handle(exchange(
                "POST",
                b"<llsd><array><integer>1</integer></array></llsd>".to_vec(),
            ))
            .await;
        assert_eq!(answer.status, StatusCode::BAD_REQUEST);

        // Malformed LLSD is the 400.
        let answer = caps
            .handle(exchange("POST", b"not llsd at all".to_vec()))
            .await;
        assert_eq!(answer.status, StatusCode::BAD_REQUEST);

        // A location array of one is the IndexOutOfRange 400.
        let mut short = Llsd::new_map();
        let mut loc = Llsd::new_array();
        loc.push(Llsd::Real(4.0));
        short.insert("location", loc);
        let answer = caps.handle(exchange("POST", to_xml(&short))).await;
        assert_eq!(answer.status, StatusCode::BAD_REQUEST);

        // Another cap's name is a miss, left to the next service.
        let mut other = exchange("POST", to_xml(&body_region_id(4.0, 8.0, REGION)));
        other.name = "FetchInventory2".to_owned();
        assert!(!caps.handle(other).await.handled);
    }

    /// The frame wiring, which every other test in this file leaves out: each
    /// of them builds the cap with `frame: None`, so neither `startup.rs`'s
    /// `ParcelIdCaps::new(terrain.clone(), config.handle(), config.id, …)` nor
    /// the `self.frame.as_deref().and_then(TerrainFrame::parcels)` read in
    /// `handle` had a test behind it. A cap wired to `None`, or a `handle` that
    /// never looked at the frame, answered the point's synthetic id at every
    /// local point and the suite stayed green.
    ///
    /// This builds a real frame the way `load_terrain` does —
    /// `TerrainFrame::start_region` over the region's parcel map, with no
    /// heightmap — and asserts the parcel's own fake id comes back through
    /// `handle` on both branches that name this region. The frameless cap at
    /// the end answers the synthetic id for the same point, so the two
    /// assertions above only hold if the frame was read.
    #[tokio::test]
    async fn the_frame_supplies_the_parcels_fake_id() {
        let frame = Arc::new(
            TerrainFrame::start_region(None, Some(test_parcel_cover(Uuid::from_u128(7), 0)))
                .expect("a region with no heightmap still starts a frame"),
        );
        // The frame carries the map, so the read in `handle` finds one.
        assert!(frame.parcels().is_some(), "the frame holds the parcel map");
        let framed = ParcelIdCaps::new(
            Some(Arc::clone(&frame)),
            HANDLE,
            REGION,
            SCOPE,
            Arc::new(NoGrid),
        );

        // One parcel covers the whole 256 m region, so its last marked cell is
        // (63, 63) and its fake id packs 63 * 4 = 252 on each axis. Both the
        // `region_id` and the `region_handle` branch reach it through the
        // frame's map rather than through the point.
        // fixtures/parcel-id/cases.txt line 32: handle 281474976776192,
        // x=252, y=252.
        for body in [
            body_region_id(4.0, 8.0, REGION),
            body_handle(4.0, 8.0, HANDLE),
        ] {
            let answer = framed.handle(exchange("POST", to_xml(&body))).await;
            assert_eq!(answer.status, StatusCode::OK);
            assert_eq!(
                answer.body,
                b"<llsd><map><key>parcel_id</key><uuid>00000100-0000-0100-fc00-0000fc000000</uuid></map></llsd>",
                "the parcel's own fake id, not the synthetic id of the clicked point"
            );
        }

        // The contrast: the same point on a frameless cap answers the
        // synthetic id, which is what a dropped frame would make every local
        // point answer.
        // fixtures/parcel-id/cases.txt line 11: handle 281474976776192,
        // x=4, y=8.
        let answer = caps(None)
            .handle(exchange("POST", to_xml(&body_region_id(4.0, 8.0, REGION))))
            .await;
        assert_eq!(
            answer.body,
            b"<llsd><map><key>parcel_id</key><uuid>00000100-0000-0100-0400-000008000000</uuid></map></llsd>",
            "a frameless cap answers the synthetic id, so the two above prove the frame was read"
        );
    }

    /// The cap through the real HTTP path: the seed answers the cap's URL and a
    /// POST to that URL is answered by `handle`, the way `BakeUploads`'
    /// end-to-end test does for `UploadBakedTexture`. With no frame the parcel
    /// map is absent, so a local region id answers the synthetic id, a remote
    /// one the zero id — the grid here names no region — and a short
    /// `location` the 400.
    #[tokio::test]
    async fn the_cap_answers_a_parcel_id_over_http() {
        use std::net::SocketAddr;
        let caps = Arc::new(ParcelIdCaps::new(
            None,
            HANDLE,
            REGION,
            SCOPE,
            Arc::new(NoGrid),
        ));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let base = format!("http://{address}");
        let mut grants = CapGrantSet::default();
        grants.grant("RemoteParcelRequest", CapTarget::Local);
        let registry = CapsRegistry::with_grants(&base, grants, Some(caps.service())).unwrap();
        let viewer = Uuid::from_u128(1);
        registry
            .register_agent(&format!("/CAPS/{viewer}0000/"), viewer)
            .unwrap();
        tokio::spawn(async move {
            let _ = axum::serve(
                listener,
                registry
                    .router()
                    .into_make_service_with_connect_info::<SocketAddr>(),
            )
            .await;
        });
        let client = reqwest::Client::new();
        let mut names = Llsd::new_array();
        names.push(Llsd::String("RemoteParcelRequest".to_owned()));
        let seeded = client
            .post(format!("{base}/CAPS/{viewer}0000/"))
            .header("content-type", "application/llsd+xml")
            .body(to_xml(&names))
            .send()
            .await
            .unwrap();
        assert_eq!(seeded.status(), reqwest::StatusCode::OK);
        let seed_map = ferroan_llsd::from_xml(&seeded.bytes().await.unwrap()).unwrap();
        let url = seed_map.get("RemoteParcelRequest").as_str().to_owned();
        assert!(url.starts_with(&base), "{url}");

        // A local region id with no parcel map answers the synthetic id.
        let local = client
            .post(&url)
            .body(to_xml(&body_region_id(4.0, 8.0, REGION)))
            .send()
            .await
            .unwrap();
        assert_eq!(local.status(), reqwest::StatusCode::OK);
        assert_eq!(
            local.text().await.unwrap(),
            "<llsd><map><key>parcel_id</key><uuid>00000100-0000-0100-0400-000008000000</uuid></map></llsd>"
        );

        // A remote region id answers the zero id.
        let remote = client
            .post(&url)
            .body(to_xml(&body_region_id(4.0, 8.0, OTHER)))
            .send()
            .await
            .unwrap();
        assert_eq!(remote.status(), reqwest::StatusCode::OK);
        assert_eq!(
            remote.text().await.unwrap(),
            "<llsd><map><key>parcel_id</key><uuid /></map></llsd>"
        );

        // A location array of one is the IndexOutOfRange 400.
        let mut short = Llsd::new_map();
        let mut loc = Llsd::new_array();
        loc.push(Llsd::Real(4.0));
        short.insert("location", loc);
        let refused = client.post(&url).body(to_xml(&short)).send().await.unwrap();
        assert_eq!(refused.status(), reqwest::StatusCode::BAD_REQUEST);
    }

    /// The production arrangement: `main.rs` registers this service ahead of the
    /// viewer-bake and fetch caps
    /// (`compose(parcel_caps.service(), compose(bakes.service(), fetch.service()))`),
    /// so the composition must answer this cap itself and pass every other name
    /// on to the fallback. `compose` has no test of its own, and a composition
    /// that swallowed a miss would take the bake and fetch caps down with it:
    /// this cap is the only one of the three a viewer asks for rarely.
    #[tokio::test]
    async fn the_composition_answers_this_cap_and_passes_the_rest_on() {
        use std::sync::atomic::{AtomicUsize, Ordering};

        let hits = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&hits);
        let fallback: CapService = Arc::new(move |_exchange: CapExchange| {
            let counter = Arc::clone(&counter);
            Box::pin(async move {
                counter.fetch_add(1, Ordering::SeqCst);
                CapAnswer {
                    handled: true,
                    status: StatusCode::OK,
                    content_type: "text/plain".to_owned(),
                    body: b"fallback".to_vec(),
                    content_range: None,
                }
            })
        });
        let composed = crate::viewer_bakes::compose(Arc::new(caps(None)).service(), fallback);

        // This cap is answered here, with the recorded reply, and the fallback
        // never runs for it.
        let answer = composed(exchange("POST", to_xml(&body_region_id(4.0, 8.0, REGION)))).await;
        assert!(answer.handled);
        assert_eq!(answer.status, StatusCode::OK);
        assert_eq!(
            answer.body,
            b"<llsd><map><key>parcel_id</key><uuid>00000100-0000-0100-0400-000008000000</uuid></map></llsd>"
        );
        assert_eq!(hits.load(Ordering::SeqCst), 0);

        // A name this service does not own reaches the fallback, which answers
        // it: a composition that dropped the miss would leave it unanswered.
        let mut other = exchange("POST", to_xml(&body_region_id(4.0, 8.0, REGION)));
        other.name = "UploadBakedTexture".to_owned();
        let answer = composed(other).await;
        assert!(answer.handled);
        assert_eq!(answer.body, b"fallback");
        assert_eq!(hits.load(Ordering::SeqCst), 1);
    }

    // --- Q701c: the remote branches -----------------------------------------
    //
    // Every expected value below is a `remote`, `remote-self`, `remote-id`,
    // `r2w` or `l2h` line of fixtures/parcel-id/cases.txt, printed by
    // tools/parcel-id-oracle's transcription of the pin (LandManagementModule.cs
    // 2233-2258, 2268-2274; Util.cs 398-401, 426-430) and not computed here.

    /// The remote `region_handle` branch on the oracle's R1 case: the handle
    /// sits 20 m inside the answered region's Y edge, so the loc subtraction
    /// is load-bearing — a port that drops it reads wy as 296, clamps, and
    /// answers (10, 20) where the pin answers (10, 40). The recorded call also
    /// fixes the lookup the branch made: the region's own scope and the
    /// handle's world point, split by `RegionHandleToWorldLoc`.
    #[tokio::test]
    async fn the_remote_handle_branch_resolves_the_recorded_case() {
        let grid = Arc::new(StubGrid::new(Some(located(512, 256)), None));
        let calls = Arc::clone(&grid.calls);
        let caps = capped_with(Arc::clone(&grid));
        // remote case=R1 handle=2199023255828 locX=512 locY=256 x=10 y=20
        // wx=10 wy=40 clamped=false infohandle=2199023255808
        // fake=00010000-0002-0000-0a00-000028000000
        let body = body_handle(10.0, 20.0, 2199023255828);
        let answer = caps.handle(exchange("POST", to_xml(&body))).await;
        assert_eq!(answer.status, StatusCode::OK);
        assert_eq!(
            answer.body,
            b"<llsd><map><key>parcel_id</key><uuid>00010000-0002-0000-0a00-000028000000</uuid></map></llsd>"
        );
        // 2235-2236: the lookup runs at the handle's world point, in the
        // region's scope. The world point (512, 276) is the requested handle's
        // own split, not the request's x/y.
        assert_eq!(
            recorded(&calls),
            vec![format!("position {SCOPE} 512 276")],
            "the branch asked GetRegionByPosition at the handle's world point"
        );
    }

    /// The clamp resets both axes to the request point (2243-2247), the
    /// oracle's R2 case: wy passes the region size, so the recorded pair is
    /// (10, 100) — a clamp to the region's last metre answers (255, 255), no
    /// clamp (10, 300). The per-axis reset R2 cannot make is R6's, below.
    #[tokio::test]
    async fn the_clamp_resets_both_axes_to_the_request_point() {
        let grid = Arc::new(StubGrid::new(Some(located(512, 256)), None));
        let caps = capped_with(Arc::clone(&grid));
        // remote case=R2 handle=2199023256008 locX=512 locY=256 x=10 y=100
        // wx=10 wy=100 clamped=true infohandle=2199023255808
        // fake=00010000-0002-0000-0a00-000064000000
        let body = body_handle(10.0, 100.0, 2199023256008);
        let answer = caps.handle(exchange("POST", to_xml(&body))).await;
        assert_eq!(
            answer.body,
            b"<llsd><map><key>parcel_id</key><uuid>00010000-0002-0000-0a00-000064000000</uuid></map></llsd>"
        );
    }

    /// The clamp's three boundaries. R6 is the per-axis contrast: ax sits in
    /// range with a nonzero offset (30, the handle's world X being 20 m inside
    /// the region) while ay clamps, so the pin's reset-both-axes answers
    /// (10, 100) where a per-axis reset answers (30, 100) — R2's world X sits
    /// on the region's loc, where the two coincide. R7 and R8 sit exactly on
    /// the region size, ay 256 and ax 256, where the pin's `>=` (2243) clamps
    /// and a `>` port answers the unclamped pair (7, 256) and (256, 44).
    #[tokio::test]
    async fn the_clamp_comparison_is_at_least_and_resets_both_axes() {
        // remote case=R6 handle=2284922601928 locX=512 locY=256 x=10 y=100
        // wx=10 wy=100 clamped=true infohandle=2199023255808
        // fake=00010000-0002-0000-0a00-000064000000
        let grid = Arc::new(StubGrid::new(Some(located(512, 256)), None));
        let caps = capped_with(Arc::clone(&grid));
        let body = body_handle(10.0, 100.0, 2284922601928);
        let answer = caps.handle(exchange("POST", to_xml(&body))).await;
        assert_eq!(
            answer.body,
            b"<llsd><map><key>parcel_id</key><uuid>00010000-0002-0000-0a00-000064000000</uuid></map></llsd>",
            "the in-range axis resets too, not only the offending one"
        );

        // remote case=R7 handle=2199023256052 locX=512 locY=256 x=7 y=12
        // wx=7 wy=12 clamped=true infohandle=2199023255808
        // fake=00010000-0002-0000-0700-00000c000000
        let grid = Arc::new(StubGrid::new(Some(located(512, 256)), None));
        let caps = capped_with(Arc::clone(&grid));
        let body = body_handle(7.0, 12.0, 2199023256052);
        let answer = caps.handle(exchange("POST", to_xml(&body))).await;
        assert_eq!(
            answer.body,
            b"<llsd><map><key>parcel_id</key><uuid>00010000-0002-0000-0700-00000c000000</uuid></map></llsd>",
            "ay exactly at the region size clamps"
        );

        // remote case=R8 handle=2439541424428 locX=512 locY=256 x=200 y=0
        // wx=200 wy=0 clamped=true infohandle=2199023255808
        // fake=00010000-0002-0000-c800-000000000000
        let grid = Arc::new(StubGrid::new(Some(located(512, 256)), None));
        let caps = capped_with(Arc::clone(&grid));
        let body = body_handle(200.0, 0.0, 2439541424428);
        let answer = caps.handle(exchange("POST", to_xml(&body))).await;
        assert_eq!(
            answer.body,
            b"<llsd><map><key>parcel_id</key><uuid>00010000-0002-0000-c800-000000000000</uuid></map></llsd>",
            "ax exactly at the region size clamps"
        );
    }

    /// The subtract and the add wrap like the pin's unchecked uint arithmetic.
    /// The oracle's R3 case wraps and clamps back to the request point; its
    /// R4 case is the one a saturating port fails: the wrapped sum lands at 4,
    /// under the size, so no clamp runs and the recorded id packs (4, 8) where
    /// a saturating subtraction packs (12, 8). A checked port panics in the
    /// debug and overflow-checks runs instead of answering either.
    #[tokio::test]
    async fn the_underflow_wraps_where_a_saturating_read_differs() {
        // remote case=R3 handle=1288490189100 locX=512 locY=512 x=4 y=8
        // wx=4 wy=8 clamped=true infohandle=2199023256064
        // fake=00020000-0002-0000-0400-000008000000
        let grid = Arc::new(StubGrid::new(Some(located(512, 512)), None));
        let caps = capped_with(Arc::clone(&grid));
        let body = body_handle(4.0, 8.0, 1288490189100);
        let answer = caps.handle(exchange("POST", to_xml(&body))).await;
        assert_eq!(
            answer.body,
            b"<llsd><map><key>parcel_id</key><uuid>00020000-0002-0000-0400-000008000000</uuid></map></llsd>"
        );

        // remote case=R4 handle=1065151889920 locX=256 locY=512 x=12 y=8
        // wx=4 wy=8 clamped=false infohandle=1099511628288
        // fake=00020000-0001-0000-0400-000008000000
        let grid = Arc::new(StubGrid::new(Some(located(256, 512)), None));
        let caps = capped_with(Arc::clone(&grid));
        let body = body_handle(12.0, 8.0, 1065151889920);
        let answer = caps.handle(exchange("POST", to_xml(&body))).await;
        assert_eq!(
            answer.body,
            b"<llsd><map><key>parcel_id</key><uuid>00020000-0001-0000-0400-000008000000</uuid></map></llsd>",
            "the wrapped sum, not the saturating (12, 8)"
        );
    }

    /// The sub-branch at 2248-2252: the grid names this region back, so the
    /// clipped lookup runs at the adjusted point. The oracle's R5 case names
    /// the fixture region from inside it with a handle that is not the region's
    /// own, adjusts to (10, 220), and records the cell (2, 55) the lookup
    /// lands on and the synthetic id (10, 220) packs over the fixture handle —
    /// which the frameless cap answers, and the framed cap answers with the
    /// parcel's own fake id over the cover map instead. The cover map's fake id
    /// is the same at every cell, so no single assertion catches both wrong
    /// ports; each catches one, from its own side. A port that skipped the
    /// lookup answers the synthetic id (10, 220) on the framed cap, where the
    /// parcel's fake id belongs — reddening that assertion while the frameless
    /// contrast still matches the recording. A port that ran the lookup at the
    /// request point (10, 20) finds the same cover parcel on the framed cap
    /// but packs (10, 20) into the frameless cap's synthetic id, past the
    /// recorded (10, 220) — reddening that one instead. The recorded cell
    /// (2, 55) is the adjusted point over the four-metre grid, so the
    /// assertion on the packed point pins the lookup's cell.
    #[tokio::test]
    async fn the_sub_branch_runs_the_clipped_lookup_when_the_grid_names_us_back() {
        let frame = Arc::new(
            TerrainFrame::start_region(None, Some(test_parcel_cover(Uuid::from_u128(7), 0)))
                .expect("a region with no heightmap still starts a frame"),
        );
        // The stub answers the region at the fixture's own loc, so the
        // answered handle is this region's: the sub-branch.
        let grid = Arc::new(StubGrid::new(Some(located(65536, 65536)), None));
        let calls = Arc::clone(&grid.calls);
        let framed_grid: Arc<dyn RemoteParcelGrid> = grid.clone();
        let framed =
            ParcelIdCaps::new(Some(Arc::clone(&frame)), HANDLE, REGION, SCOPE, framed_grid);
        // remote-self case=R5 handle=281474976776392 x=10 y=20 cell=2,55
        // fake=00000100-0000-0100-0a00-0000dc000000
        let body = body_handle(10.0, 20.0, 281474976776392);
        let answer = framed.handle(exchange("POST", to_xml(&body))).await;
        assert_eq!(
            answer.body,
            b"<llsd><map><key>parcel_id</key><uuid>00000100-0000-0100-fc00-0000fc000000</uuid></map></llsd>",
            "the clipped lookup found the cover parcel at the adjusted point (10, 220), not the synthetic id at it"
        );
        assert_eq!(
            recorded(&calls),
            vec![format!("position {SCOPE} 65536 65736")],
            "the lookup ran at the requested handle's world point"
        );

        // The frameless contrast: the same request answers the synthetic id
        // the oracle recorded for the sub-branch's null-land case.
        let caps = capped_with(grid);
        let answer = caps.handle(exchange("POST", to_xml(&body))).await;
        assert_eq!(
            answer.body,
            b"<llsd><map><key>parcel_id</key><uuid>00000100-0000-0100-0a00-0000dc000000</uuid></map></llsd>",
            "the recorded remote-self synthetic id over the fixture handle"
        );
    }

    /// The remote `region_id` branch, 2268-2274: the answered region's handle
    /// packs the request point as sent — no adjustment and no clamp, so the
    /// oracle's I2 point past the region size packs 300 and 260 as written
    /// where a clamping port answers 255. The recorded call fixes the scope
    /// and the requested id the lookup carried.
    #[tokio::test]
    async fn the_remote_id_branch_packs_the_regions_handle_and_the_point_as_sent() {
        let handle = 2199023256320; // remote-id locX=512 locY=768
        let grid = Arc::new(StubGrid::new(None, Some(handle)));
        let calls = Arc::clone(&grid.calls);
        let caps = capped_with(Arc::clone(&grid));
        // remote-id locX=512 locY=768 x=100 y=50 handle=2199023256320
        // fake=00030000-0002-0000-6400-000032000000
        let body = body_region_id(100.0, 50.0, OTHER);
        let answer = caps.handle(exchange("POST", to_xml(&body))).await;
        assert_eq!(
            answer.body,
            b"<llsd><map><key>parcel_id</key><uuid>00030000-0002-0000-6400-000032000000</uuid></map></llsd>"
        );
        assert_eq!(
            recorded(&calls),
            vec![format!("uuid {SCOPE} {OTHER}")],
            "the branch asked GetRegionByUUID at the requested id, in the region's scope"
        );

        // remote-id locX=512 locY=768 x=300 y=260 handle=2199023256320
        // fake=00030000-0002-0000-2c01-000004010000
        let grid = Arc::new(StubGrid::new(None, Some(handle)));
        let caps = capped_with(Arc::clone(&grid));
        let body = body_region_id(300.0, 260.0, OTHER);
        let answer = caps.handle(exchange("POST", to_xml(&body))).await;
        assert_eq!(
            answer.body,
            b"<llsd><map><key>parcel_id</key><uuid>00030000-0002-0000-2c01-000004010000</uuid></map></llsd>",
            "the point as sent, past the region size, unclamped"
        );
    }

    /// A failed read answers the zero id at HTTP 200, the connector's catch:
    /// both branches take it, and neither the 400 nor a panic is the pin's
    /// answer (GridServicesConnector.cs 243-248, 286-290).
    #[tokio::test]
    async fn a_grid_failure_answers_the_zero_id_like_the_connectors_catch() {
        let grid = Arc::new(StubGrid::failing());
        let caps = capped_with(Arc::clone(&grid));
        let body = body_handle(4.0, 8.0, HANDLE ^ 0xdead);
        let answer = caps.handle(exchange("POST", to_xml(&body))).await;
        assert_eq!(answer.status, StatusCode::OK);
        assert_eq!(
            answer.body,
            b"<llsd><map><key>parcel_id</key><uuid /></map></llsd>"
        );

        let grid = Arc::new(StubGrid::failing());
        let caps = capped_with(Arc::clone(&grid));
        let body = body_region_id(4.0, 8.0, OTHER);
        let answer = caps.handle(exchange("POST", to_xml(&body))).await;
        assert_eq!(answer.status, StatusCode::OK);
        assert_eq!(
            answer.body,
            b"<llsd><map><key>parcel_id</key><uuid /></map></llsd>"
        );
    }

    /// The short-handle case Q701a's found doc pins for this row: a 0- to
    /// 7-byte `region_handle` binary reads as handle 0 and takes the remote
    /// branch — a grid lookup that could succeed, not the zero id on sight.
    /// The oracle's R0 case is the grid with a region at the origin: the
    /// zero handle splits to (0, 0), the lookup answers, and the synthetic id
    /// packs the request point over the zero handle.
    #[tokio::test]
    async fn a_short_handle_takes_the_remote_branch_and_can_succeed() {
        let grid = Arc::new(StubGrid::new(Some(located(0, 0)), None));
        let calls = Arc::clone(&grid.calls);
        let caps = capped_with(Arc::clone(&grid));
        // A four-byte binary: BytesToUInt64Big reads 0 (Util.cs 2476-2481).
        let mut body = Llsd::new_map();
        let mut loc = Llsd::new_array();
        loc.push(Llsd::Real(4.0));
        loc.push(Llsd::Real(8.0));
        body.insert("location", loc);
        body.insert("region_handle", Llsd::Binary(vec![0x00, 0x01, 0x00, 0x00]));
        // remote case=R0 handle=0 locX=0 locY=0 x=4 y=8 wx=4 wy=8
        // clamped=false infohandle=0 fake=00000000-0000-0000-0400-000008000000
        let answer = caps.handle(exchange("POST", to_xml(&body))).await;
        assert_eq!(
            answer.body,
            b"<llsd><map><key>parcel_id</key><uuid>00000000-0000-0000-0400-000008000000</uuid></map></llsd>"
        );
        assert_eq!(
            recorded(&calls),
            vec![format!("position {SCOPE} 0 0")],
            "the short handle took the grid lookup, not the zero id"
        );
    }

    /// The remote branch through the production path: the real `GridClient`
    /// over a local grid server, the real cap in the real registry, and the
    /// reply the viewer receives. The server answers the oracle's R1 region
    /// and records the request, so the wire the branch posted — the method,
    /// the scope, the handle's world point — is asserted next to the recorded
    /// reply id. A branch that posted the request point instead of the world
    /// point, or another scope, reddens here while every stub test stays
    /// green.
    #[tokio::test]
    async fn the_remote_handle_crosses_the_real_grid_client_over_http() {
        use std::net::SocketAddr;
        use std::sync::{Arc as StdArc, Mutex};

        // The grid server's answer: the R1 region, in the wire form
        // GridServerPostHandler's result map carries.
        let mut region = ferroan_http::FieldMap::new();
        for (key, value) in [
            ("uuid", Uuid::from_u128(7).to_string()),
            ("locX", "512".to_string()),
            ("locY", "256".to_string()),
            ("sizeX", "256".to_string()),
            ("sizeY", "256".to_string()),
            ("regionName", "Stub".to_string()),
            ("serverIP", "127.0.0.1".to_string()),
            ("serverPort", "9100".to_string()),
        ] {
            region.insert(key.to_owned(), ferroan_http::Field::Str(value.to_owned()));
        }
        let mut ok = ferroan_http::FieldMap::new();
        ok.insert("result".to_owned(), ferroan_http::Field::Map(region));
        let ok_xml = ferroan_http::build_xml_response(&ok).expect("the reply builds");

        let seen: StdArc<Mutex<Vec<String>>> = StdArc::new(Mutex::new(Vec::new()));
        let recorded = StdArc::clone(&seen);
        let app = axum::Router::new().fallback(move |body: String| {
            recorded.lock().expect("the test's own mutex").push(body);
            let ok_xml = ok_xml.clone();
            async move {
                (
                    axum::http::StatusCode::OK,
                    [(axum::http::header::CONTENT_TYPE, "application/xml")],
                    ok_xml,
                )
            }
        });
        let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let grid_base = format!("http://{}", socket.local_addr().unwrap());
        let serving = tokio::spawn(async move { axum::serve(socket, app).await.unwrap() });

        // The cap over the real grid client, in the real registry.
        let grid: Arc<dyn RemoteParcelGrid> = Arc::new(GridClient::from_base(&grid_base));
        let caps = Arc::new(ParcelIdCaps::new(None, HANDLE, REGION, SCOPE, grid));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let mut grants = CapGrantSet::default();
        grants.grant("RemoteParcelRequest", CapTarget::Local);
        let registry = CapsRegistry::with_grants(&base, grants, Some(caps.service())).unwrap();
        let viewer = Uuid::from_u128(1);
        registry
            .register_agent(&format!("/CAPS/{viewer}0000/"), viewer)
            .unwrap();
        tokio::spawn(async move {
            let _ = axum::serve(
                listener,
                registry
                    .router()
                    .into_make_service_with_connect_info::<SocketAddr>(),
            )
            .await;
        });

        let client = reqwest::Client::new();
        let mut names = Llsd::new_array();
        names.push(Llsd::String("RemoteParcelRequest".to_owned()));
        let seeded = client
            .post(format!("{base}/CAPS/{viewer}0000/"))
            .header("content-type", "application/llsd+xml")
            .body(to_xml(&names))
            .send()
            .await
            .unwrap();
        let seed_map = ferroan_llsd::from_xml(&seeded.bytes().await.unwrap()).unwrap();
        let url = seed_map.get("RemoteParcelRequest").as_str().to_owned();

        // The R1 request: the handle 2199023255828 over the point (10, 20).
        let answered = client
            .post(&url)
            .body(to_xml(&body_handle(10.0, 20.0, 2199023255828)))
            .send()
            .await
            .unwrap();
        assert_eq!(answered.status(), reqwest::StatusCode::OK);
        assert_eq!(
            answered.text().await.unwrap(),
            "<llsd><map><key>parcel_id</key><uuid>00010000-0002-0000-0a00-000028000000</uuid></map></llsd>",
            "the recorded R1 id over the real HTTP path"
        );

        // The request the grid server saw: the method, the region's scope and
        // the handle's world point (512, 276) — not the request's x/y.
        let requests = seen.lock().expect("the test's own mutex").clone();
        assert_eq!(requests.len(), 1, "one grid read: {}", requests.len());
        let request = &requests[0];
        assert!(
            request.contains("METHOD=get_region_by_position"),
            "{request}"
        );
        assert!(request.contains(&format!("SCOPEID={SCOPE}")), "{request}");
        assert!(request.contains("X=512"), "{request}");
        assert!(request.contains("Y=276"), "{request}");
        serving.abort();
    }
}
