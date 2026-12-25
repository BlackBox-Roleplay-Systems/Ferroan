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
//   Source/OpenSim.Server.Handlers/Map/MapAddServerConnector.cs
//   Source/OpenSim.Server.Handlers/Map/MapGetServerConnector.cs
//   Source/OpenSim.Server.Handlers/Map/MapRemoveServerConnector.cs
//   Source/OpenSim.Services.MapImageService/MapImageService.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a (Pin10)
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The map image service: three connectors each on the listener its own entry
//! names, the tile folder a C# server and this one share, and the bounded
//! zoom worker — one per [`MapImageHttp::open`], where the pin's queue is
//! static.
//!
//! [`MapAddServerConnector`] and [`MapRemoveServerConnector`] are the pin's
//! simple stream handlers — an exact `/map` and `/removemap` path, any method
//! — and [`MapGetServerConnector`] is the `GET:/map` stream handler behind
//! them, whose prefix match is what serves `/map/<name>`, `/map//x` and the
//! recorded `/mapping/whatever` quirk. [`http`] holds that dispatch in the
//! order the pin's `BaseHttpServer.HandleRequest` runs it, [`service`] the
//! tile store and the water tile, and [`zoom`] the pin's
//! `ZoomTileWorkQueue` as one long-lived task.
//!
//! The tiles folder layout is the pin's — `<TilesStoragePath>/<scope>/
//! map-<level>-<x>-<y>-objects.jpg` — so one folder can be shared by a C#
//! server and this one, the sharing the brief asks for. The port keeps the
//! pin's guards where they change an answer (the region and address checks of
//! the grid-on recording, the shard header on the two form handlers) and
//! bounds what the pin leaves unbounded, each bound with its limit id under
//! `docs/limits/`: the form body, the decoded upload, the image's pixel span,
//! the tile coordinate span, a served file's size, the served name's path
//! containment, the zoom queue's depth, the GET handler's wait and the
//! header walk's iteration cap. That ninth is the port's own cost bound —
//! the pin hands the scan to Skia's `DecodeBounds` and sets no cap of its
//! own, while the port re-reads the markers and stops at
//! `MAX_MARKER_SEGMENTS`. The recording of all of it is `fixtures/mapimage`,
//! replayed by `tools/mapimage-oracle` and documented in
//! `docs/testing/oracles/mapimage.md`.

mod http;
mod service;
mod zoom;

pub use http::{
    ADD_CONNECTOR, GET_CONNECTOR, MapImageError, MapImageHttp, REMOVE_CONNECTOR, SECTION,
};
pub use service::{MapImageService, ServiceError};
