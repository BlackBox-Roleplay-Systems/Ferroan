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
