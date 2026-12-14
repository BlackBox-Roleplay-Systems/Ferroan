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
//     (GetAndSendBlocksInternal 1059-1063, the GetRegionRange call)
//   Source/OpenSim.Services.Connectors/Grid/GridServicesConnector.cs
//     (GetRegionRange 425-474, whose catch answers an empty list)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// The queue, the spam block and the replies live in
// crates/ferroan-client/src/world_map.rs. This module is only the rectangle
// query behind it, which is what `m_scene.GridService` is in C#.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The grid side of the world map: the rectangle query the block worker asks.
//!
//! `WorldMapModule` reads `m_scene.GridService.GetRegionRange(scopeID,
//! minX * RegionSize, maxX * RegionSize, minY * RegionSize, maxY * RegionSize)`
//! (WorldMapModule.cs 1059-1063). On a region that interface is a
//! `GridServicesConnector`, whose `GetRegionRange` posts the rectangle to Robust
//! and answers an empty list when the call fails, when the reply is empty, or
//! when one row cannot be read (GridServicesConnector.cs 438-473). So a failed
//! query is an empty range here too, and the world map turns that into its
//! single-cell `NonExistent` answer rather than an error.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use ferroan_client::{MapBlockRow, MapBlockSource};
use uuid::Uuid;

use crate::config::RegionConfig;
use crate::grid::GridClient;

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
