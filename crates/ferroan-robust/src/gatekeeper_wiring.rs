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
//   Source/OpenSim.Server.Handlers/Hypergrid/GatekeeperServerConnector.cs
//   Source/OpenSim.Services.HypergridService/GatekeeperService.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The gatekeeper's seat on the root dispatch, out of `main.rs` where no test
//! reaches it: the section gate that decides whether
//! `GatekeeperServiceInConnector` is built at all, and the two methods
//! `GatekeeperServerConnector.cs` 89–90 register when it is.
//! `tests/gatekeeper_registration.rs` spawns the binary from one ini carrying
//! the section and one without it.

use std::sync::Arc;

use ferroan_config::Config;
use ferroan_services::grid::{Gatekeeper, GridService, SystemClock, gatekeeper_root_table};
use ferroan_services::regions::RegionStore;
use ferroan_services::root::RootTable;

/// Whether `[GatekeeperService]` is configured, which is the connector's own
/// test: `GatekeeperServerConnector.cs` 56–63 reads the section and leaves the
/// service null when it is absent, and 64–65 throws on the null. Ferroan's
/// answer to a connector that is not selected is to register nothing, so the
/// section's absence is the off arm and not a refusal.
pub fn gatekeeper_enabled(config: &Config) -> bool {
    config
        .section_names()
        .any(|name| name == "GatekeeperService")
}

/// The table `GatekeeperServerConnector.cs` 89–90 registers — `link_region`
/// and `get_region`, both with `keepAlive: false` — or `None` on the off arm.
///
/// The gatekeeper answers over the grid service this process opened. The pin's
/// `GatekeeperService` constructor loads `GridService` and `PresenceService` as
/// plugins of its own (78–104), which is a second instance over the same store;
/// one Ferroan process holds one grid service and the opened one is shared
/// rather than opened twice. [`Gatekeeper::open`]'s refusal — the empty
/// `GridService` or `PresenceService` key, the `GatekeeperURI` no host parse
/// accepts — is the binary's startup refusal, which is what the pin's throw at
/// `GatekeeperService.cs` 119–124 and the connector's at 64–65 are.
///
/// `tests/gatekeeper_registration.rs` witnesses both arms through the process
/// this module is extracted for, because the binary's own `if` is unreachable
/// from a test: one ini with `[GatekeeperService]` and one without it, and the
/// section the only difference. The off arm's root answers `-32601` for both
/// names while another connector's method answers on the same listener; the on
/// arm answers the recording's own `link_region` request with the recording's
/// own reply bytes.
pub fn gatekeeper_root(
    config: &Config,
    service: Arc<GridService<dyn RegionStore, SystemClock>>,
) -> Result<Option<RootTable>, String> {
    if !gatekeeper_enabled(config) {
        return Ok(None);
    }
    let gatekeeper = Gatekeeper::open(config, service).map_err(|error| error.to_string())?;
    Ok(Some(gatekeeper_root_table(Arc::new(gatekeeper))))
}
