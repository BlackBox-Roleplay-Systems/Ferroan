// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The URL host bridge: the engine's URL calls to the region's URL module —
//! the four of P4.F3.9 (Q373) and the three of P4.33b that answer and read a
//! request (Q844b).
//!
//! The pin's calls are inline shims (`SyscallShim.cs` 4397-4428, the table
//! ids 341 to 344) into `LSLSystemAPI.cs` 15393-15421: `llRequestURL` and
//! `llRequestSecureURL` run `UrlModule.RequestURL` /
//! `RequestSecureURL` (`UrlModule.cs` 223-284 and 286-352) under
//! `WhileOurs`, `llReleaseURL` runs `ReleaseURL` (354-377) and
//! `llGetFreeURLs` runs `GetFreeUrls` (453-456). This file is the
//! Ferroan-original bridge those bodies reach through: the engine holds a
//! [`UrlHost`] for the session and calls it on the script thread inside
//! the call, as the pin runs the module on the engine's own thread. The
//! module behind the bridge is the port in [`crate::lsl_http`]; the bridge
//! maps its outcomes to the three arguments the pin's `PostScriptEvent`
//! carries (227-230: the key, the status word, and the URL with the legacy
//! ending slash or the denial reason) and draws the key the pin draws from
//! `UUID.Random` inside `RequestURL` (225, 288) — the ported module takes
//! its code from the caller, so the host draws it here.
//!
//! The behaviour sources are OpenSim-Tranquillity at Pin10
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a`
//! (`Source/Phlox.ScriptEngine/LSLSystemAPI.cs`,
//! `Source/OpenSim.Region.CoreModules/Scripting/LSLHttp/UrlModule.cs`,
//! `Source/InWorldz.Phlox/Glue/SyscallShim.cs`); no code is copied. The
//! recording that proves the match is `fixtures/script-oracle/url.txt`
//! (P4.F3.9), and `crates/ferroan-region/tests/url_calls.rs` is the
//! compare.

use std::sync::{Arc, Mutex, MutexGuard};

use ferroan_scripting::{UrlHost, UrlHostSource, UrlRequestAnswer, UrlSeat};
use uuid::Uuid;

use crate::lsl_http::{AllowXss, UrlAsk, UrlModule, UrlOutcome};

/// One script's view of the region's URL module: the shared module behind
/// a lock, and the script's own ids the pin's `RequestURL` reads from the
/// host part and the item (`UrlModule.cs` 243-248: `hostID`, `groupID`,
/// `itemID`).
///
/// The pin keeps one module per region and every script's calls run
/// through it (`World.RequestModuleInterface<IUrlModule>`), so the free
/// count and the map are region state: the bridge holds the module by
/// `Arc`, and every script of the region shares it. The module is
/// `Send + Sync` behind the lock, and the engine calls the bridge only on
/// the script thread, inside one call.
pub struct ScriptUrlHost {
    module: Arc<Mutex<UrlModule>>,
    item: Uuid,
    part: Uuid,
    group: Uuid,
}

impl ScriptUrlHost {
    /// The bridge for one script: the region's shared module, and the
    /// script's item id, its part's id and its group's id.
    pub fn new(module: Arc<Mutex<UrlModule>>, item: Uuid, part: Uuid, group: Uuid) -> Self {
        Self {
            module,
            item,
            part,
            group,
        }
    }
}

/// Locks the module. A poisoned module keeps its state: every entry below
/// is a plain map operation the pin runs without a failure path, and a
/// panic elsewhere in the region does not make the URL map inconsistent
/// (the same recovery `status.rs` and `staff.rs` take).
fn lock(module: &Arc<Mutex<UrlModule>>) -> MutexGuard<'_, UrlModule> {
    module.lock().unwrap_or_else(|poison| poison.into_inner())
}

impl UrlHost for ScriptUrlHost {
    fn request(&self, secure: bool) -> Result<UrlRequestAnswer, String> {
        // The pin draws the code inside the module's request (UrlModule.cs
        // 225, 288: `UUID.Random()`); the ported module takes it from the
        // caller, so the host draws it here — a random key of the same
        // shape, and the same one the post and the return carry.
        let code = Uuid::new_v4();
        // The ll* path passes no options (`LSLSystemAPI.cs` 15398, 15407:
        // `RequestURL(..., null)`), so `allowXss` is absent; the os* names
        // take a `list options` argument and are P4.F3.9's deferred half —
        // Q418's routing patch declares them, so they compile and answer
        // its placeholder until that half binds them.
        let ask = UrlAsk {
            code,
            item: self.item,
            host: self.part,
            group: self.group,
            scene: true,
            xss: AllowXss::Absent,
        };
        let mut module = lock(&self.module);
        let outcome = if secure {
            module.request_secure_url(ask)
        } else {
            module.request_url(ask)
        };
        // The status words are the pin's literals in the post
        // (UrlModule.cs 227-230, 235-239, 279, 308-310), and the body is
        // the URL with the legacy ending slash the module keeps
        // (`event_url`), or the denial reason.
        let (status, body) = match outcome {
            UrlOutcome::Granted(granted) => ("URL_REQUEST_GRANTED", granted.event_url),
            UrlOutcome::Denied { reason, .. } => ("URL_REQUEST_DENIED", reason),
        };
        Ok(UrlRequestAnswer {
            code: code.to_string(),
            status: status.to_owned(),
            body,
        })
    }

    fn free_urls(&self) -> i32 {
        // The pin's `GetFreeUrls` (UrlModule.cs 453-456): the total minus
        // the map count, under the map's lock — the ported module's own
        // arithmetic.
        lock(&self.module).free_urls()
    }

    fn release(&self, url: &str) {
        // The pin's `ReleaseURL` (UrlModule.cs 354-377): trim the ending
        // slashes, look the map up, and remove the URL with its requests
        // when it is there; a miss returns. The module bounds the URL
        // before it copies or looks it up and reports the bound
        // (`lsl-http.url-bytes`); a URL over the cap can never be in the
        // map the module built, so the refusal is the pin's lookup-miss
        // no-op and there is nothing to answer.
        let _ = lock(&self.module).release_url(url);
    }

    fn respond(&self, request: Uuid, status: i32, body: &str) {
        // The pin's `HttpResponse` (UrlModule.cs 393-434): a request the map
        // does not hold is logged and returned from, and one already answered
        // is left alone, so both leave the caller with nothing. The module
        // bounds the body before it stores it and reports the bound
        // (`lsl-http.body-bytes`); a body over the cap is Ferroan's own
        // refusal and not a path the pin has, and it leaves the request
        // unanswered.
        let _ = lock(&self.module).http_response(request, status, body);
    }

    fn header(&self, request: Uuid, name: &str) -> String {
        // The pin's `GetHttpHeader` (UrlModule.cs 436-451) answers the stored
        // value or the empty text, and `LSLSystemAPI.llGetHTTPHeader`
        // (15346-15352) answers `?? string.Empty` over it, so the empty text
        // is the miss. The module bounds the name and reports it
        // (`lsl-http.value-bytes`); a name over the cap answers the miss too,
        // which is the one answer a request that never sent it gives.
        lock(&self.module)
            .http_header(request, name)
            .map(|read| read.value)
            .unwrap_or_default()
    }

    fn content_type(&self, request: Uuid, type_name: &str) {
        // The pin's `HttpContentType` (UrlModule.cs 378-391): a request the
        // map does not hold is logged and returned from. The module bounds the
        // mime string and reports it (`lsl-http.value-bytes`), and a string
        // over the cap leaves nothing stored, as the miss does.
        let _ = lock(&self.module).http_content_type(request, type_name);
    }
}

/// The region's source of URL bridges (Q844a): the seat-side half of the
/// door, which the frame holds for the run and boxes one [`ScriptUrlHost`]
/// from at every start.
///
/// The module is held **strongly** here, and not weakly the way
/// [`crate::service_door::ScriptServiceDoorSource`] holds its services. The
/// difference is what a holder keeps alive past its own need. A service door
/// closes over an inventory client, a grid client and the database pool, and
/// D240's rule keeps an abandoned lane worker from holding them; a URL bridge
/// holds one `Arc<Mutex<UrlModule>>`, a map of granted URLs and the requests
/// each carries, and the session holding the bridge is bounded by the script
/// thread that owns it and the frame that owns the thread — so the module
/// cannot outlive the region's run. Holding it strongly also means a start
/// can never draw a bridge for a module the region let go, which the weak
/// form would answer with the pin's no-module returns while the region was
/// still up.
///
/// This source answers **every** seat, including one whose module is off:
/// `UrlModule.cs` 227-231 posts the denial with the module's own error text
/// when `m_enabled` is false, so a disabled module needs a bridge to answer
/// through and not the absence of one. The trait's `None` is the pin's
/// no-module path, and a Ferroan region reaches it by installing no source at
/// all — which is what startup leaves it at when [`UrlModule::new`] refuses the
/// configured host or user agent for being over
/// [`HOST_BYTE_CAP`](crate::lsl_http::HOST_BYTE_CAP) and
/// [`VALUE_BYTE_CAP`](crate::lsl_http::VALUE_BYTE_CAP), or the total for being
/// over [`URL_CAP`](crate::lsl_http::URL_CAP). A `[Network]` gate that left the
/// module off with one of the three error texts is not that case: the module
/// builds, the bridge answers, and the denial carries the text.
pub struct RegionUrlSource {
    module: Arc<Mutex<UrlModule>>,
}

impl RegionUrlSource {
    /// The source over the region's one module, built at startup beside the
    /// services and installed through the frame's `set_url_source` before the
    /// script walk starts an item.
    pub fn new(module: Arc<Mutex<UrlModule>>) -> Self {
        Self { module }
    }

    /// The region's module, which the inbound listener holds beside this
    /// source: the same map the grants went into is the map a request is
    /// matched in and answered from.
    pub fn module(&self) -> Arc<Mutex<UrlModule>> {
        Arc::clone(&self.module)
    }
}

impl UrlHostSource for RegionUrlSource {
    fn host(&self, seat: UrlSeat) -> Option<Arc<dyn UrlHost>> {
        // The seat is the three ids the pin reads off the script's host, and
        // the bridge is the script's own view of the one module. A session the
        // frame started with no root carries the nil group: the pin would
        // charge the URL to the root's UUID, which this frame cannot name, so
        // the module charges the nil key and the grant still runs — refusing
        // it would refuse a URL the pin grants.
        Some(Arc::new(ScriptUrlHost::new(
            Arc::clone(&self.module),
            seat.item,
            seat.part,
            seat.group,
        )))
    }
}
