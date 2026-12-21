// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The URL host bridge: the engine's four URL calls to the region's URL
//! module (P4.F3.9, Q373).
//!
//! The pin's calls are inline shims (`SyscallShim.cs` 4397-4428, the table
//! ids 341 to 344) into `LSLSystemAPI.cs` 15393-15422: `llRequestURL` and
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

use ferroan_scripting::{UrlHost, UrlRequestAnswer};
use uuid::Uuid;

use crate::lsl_http::{AllowXss, UrlAsk, UrlModule, UrlOutcome};

/// One script's view of the region's URL module: the shared module behind
/// a lock, and the script's own ids the pin's `RequestURL` reads from the
/// host part and the item (`UrlModule.cs` 243-256: `hostID`, `groupID`,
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
        // The ll* path passes no options (`LSLSystemAPI.cs` 15401, 15409:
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
}
