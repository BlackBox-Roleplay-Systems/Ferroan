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

// Ported to Rust for Ferroan from
//   Source/OpenSim.Region.CoreModules/World/LightShare/EnvironmentModule.cs
//     (the refresh calls the module's stores make at 256 and 327, and
//      StoreOnRegion 222-248 and WindlightRefresh 259-288, which Q462's
//      two script setters call at 20951-20952 and 20988-20989)
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//     (SendRegionHandshake's `ViewerFlags |= ViewerFlags.SentTPBR` latch
//      972-982, and GetViewerCaps' preservation of it at 13783)
//   Source/OpenSim.Region.ClientStack.LindenCaps/EventQueue/EventQueueGetHandlers.cs
//     (WindlightRefreshEvent 453-458, the entry the sink enqueues)
//   at OpenSim-NGC/OpenSim-Tranquillity
//    7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: the walk itself lives in `ferroan-scene` (the frame
// runs it on its own thread, D6) and the entry in `ferroan-client`; this
// module is the region's side of both — the three sources the spec closes
// over, the three store-then-refresh completions, and the handshake's latch.
// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q569d's region seam (P5.80d): the dispatch the light-share push group
//! reaches through, the three completions the environment module's store
//! halves name, and the handshake's `SentTPBR` latch. Q569e (P5.80e) adds
//! [`viewer_delivery`], the same two closures installed once for the frame
//! thread's per-tick viewer-time delivery instead of closed over per walk.
//!
//! The pin runs `WindlightRefresh` inline on the module's own thread and
//! reads three things it owns: the caps (`m_scene.CapsModule`), the event
//! queue (`m_eventQueue`) and the light-share block (`MakeLightShareData`
//! over `m_scene.RegionEnvironment`). Ferroan splits those across crates —
//! the registry is `ferroan-client`'s, the block the scene module's — so the
//! walk takes them as the spec's closures and this module is where the
//! region answers them: [`viewer_caps`] from the registry's latched seed
//! flags, [`refresh_sink`] over [`ferroan_client::windlight_refresh_event`]
//! and `CapsRegistry::enqueue_for`, and the module's own
//! `make_light_share_data` under a short lock.
//!
//! The completions run in the pin's order — the store answers first, then
//! the refresh the store asked for: [`reset_environment`] is
//! `ResetEnvironmentSettings`'s 250-257 and 256, [`from_light_share`]
//! is 318-328, and [`store_region_environment`] is Q462's —
//! `StoreOnRegion(env)` and `WindlightRefresh(0)` at `LSLSystemAPI.cs`
//! 20951-20952 and 20988-20989, the two script setters' pair and the first
//! of the three whose caller is a script and not a cap handler or an OSSL
//! entry. The first two honour the 252-253 and 320-321 guards first: a
//! disabled module's store methods answer before their refreshes, so a
//! disabled completion walks nobody, sends nothing and answers the empty
//! report. The third reads no guard, because `StoreOnRegion` (222-248) and
//! `WindlightRefresh` (259-288) carry none and the pin's setters call both
//! on a disabled module; its own note gives the measurement. A fourth,
//! [`delete_region_environment`], is the same unguarded pair with the null
//! store — `DeleteExtEnvironmentSettings`'s 426-427 — and it is the one the
//! region's `ExtEnvironment` delete reaches; 435's parcel arm reaches
//! [`windlight_refresh`] with `for_region` false through the scene's own cell
//! clear. A fifth, [`store_cap_environment`], is the same unguarded pair with
//! the stored object held by the caller rather than read out of a slot, and it
//! covers the three sites P5.80f's two cap setters owe: 619/630 for
//! `SetExtEnvironmentSettings`'s map arm, 638/641 for its array arm and
//! 779/781 for `SetEnvironmentSettings`. 625's parcel arm reaches
//! [`windlight_refresh`] with `for_region` false through the frame's own cell
//! store instead. The OSSL entries reach the same dispatch; the AdvEnv branch's
//! estate call is pending under P5.13b whatever the caller, and the report's
//! `estate_pending` counts it.

#[cfg(test)]
use std::sync::atomic::AtomicU32;
use std::sync::{Arc, atomic::Ordering};

use ferroan_client::{CapsRegistry, windlight_refresh_event};
use ferroan_db::{Backend, Pool};
use ferroan_scene::{
    EnvironmentModule, ObjectStoreKind, SharedEnvironment, TerrainError, TerrainFrame,
    ViewerEnvironment,
    environment_door::EnvironmentStoreJob,
    light_share::{
        RefreshReport, RefreshSpec, RegionLightShareData, ViewerCapsBits, ViewerCapsState,
    },
    viewer_time::ViewerDelivery,
};
use tokio::sync::Mutex;
use uuid::Uuid;

use crate::config::ObjectStore;

/// `LLClientView.SendRegionHandshake`'s latch (972-982), for the viewer one
/// handshake packet was built for: the handshake that sends the PBR terrain
/// set leaves `ViewerFlags.SentTPBR` in the stored word, and `GetViewerCaps`
/// preserves it at 13783 so a later rebuild never drops it.
///
/// The pin's `SupportTerrainPBR` (351, private set) is latched by
/// `GetViewerCaps` itself at 13779 from the caps' `CapsFlags.TPBR`, and
/// Q621's `terrain_handshake_for` reads the registry's same flag for the
/// terrain set's choice; this latches from that flag, the two readings being
/// one. The latch is latch-only-true: nothing here clears it, as no pin path
/// clears the property bit either.
pub fn note_handshake_pbr(caps: &CapsRegistry, agent: Uuid) {
    let Some(flags) = caps.seed_flags(agent) else {
        return;
    };
    if flags.supports_terrain_pbr.load(Ordering::Acquire) {
        flags.sent_tpbr.store(true, Ordering::Release);
    }
}

/// One viewer's registration as the walk's word reads it
/// (`GetViewerCaps` 13755-13781): the registry's latched seed flags in the
/// pin's `CapsFlags` positions (`Caps.cs` 118-131), or the null cap's state
/// when the viewer has no seed here — 13755's guard, under which every OR
/// skips.
pub fn viewer_caps(caps: &CapsRegistry, agent: Uuid) -> ViewerCapsState {
    match caps.seed_flags(agent) {
        None => ViewerCapsState::none(),
        Some(flags) => ViewerCapsState {
            caps: Some(ViewerCapsBits {
                seeds_sent: flags.seeds_sent.load(Ordering::Acquire),
                object_anim: flags.object_animations.load(Ordering::Acquire),
                wl_env: flags.wl_env.load(Ordering::Acquire),
                adv_env: flags.adv_env.load(Ordering::Acquire),
                pbr: flags.supports_pbr.load(Ordering::Acquire),
                tpbr: flags.supports_terrain_pbr.load(Ordering::Acquire),
            }),
            sent_tpbr: flags.sent_tpbr.load(Ordering::Acquire),
        },
    }
}

/// `m_eventQueue.WindlightRefreshEvent(interpolate, agentId)` (280, 310): the
/// entry [`ferroan_client::windlight_refresh_event`] builds — the pin's
/// `EventQueueGetHandlers.cs` 453-458 — enqueued on the viewer's own queue,
/// which the `EventQueueGet` poll returns. The answer is whether the queue
/// took it: the pin ignores a refused enqueue and moves to the next client,
/// and the walk's report counts the refusals.
pub fn refresh_sink(caps: CapsRegistry) -> Arc<dyn Fn(Uuid, i32) -> bool + Send + Sync> {
    Arc::new(move |agent, interpolate| {
        caps.enqueue_for(agent, windlight_refresh_event(interpolate))
            .is_ok()
    })
}

/// Q569e's installed wiring: the same two answers [`viewer_caps`] and
/// [`refresh_sink`] give the light-share walk per call, bundled once for the
/// frame thread to hold for the region's lifetime.
///
/// The pin builds nothing per tick — `UpdateClientsSunTime` (941-984) reads
/// `client.GetViewerCaps()` and `m_eventQueue` off the module's own fields — so
/// this is the shape Ferroan's crate split needs and not a divergence from it.
/// It is installed once and not closed over per call because the delivery runs
/// every 2.5 s for as long as the region does, where the walk runs once per
/// store; [`TerrainFrame::set_viewer_delivery`] is the door.
pub fn viewer_delivery(caps: &CapsRegistry) -> ViewerDelivery {
    let word_caps = caps.clone();
    let sink_caps = caps.clone();
    ViewerDelivery {
        caps: Arc::new(move |agent| viewer_caps(&word_caps, agent)),
        event_sink: refresh_sink(sink_caps),
    }
}

/// One light-share refresh through the region's own sources: the walk
/// [`TerrainFrame::windlight_refresh`] runs on the frame thread, with the
/// caps the registry holds, the event the queue takes, and the block the
/// module's stored row makes — `MakeLightShareData`'s answer, built once for
/// the whole walk because the pin's `ls ??=` (284, 313) builds it once
/// however many legacy viewers the walk reaches.
///
/// `interpolate` and `for_region` are the pin's two arguments (259): the
/// refresh the module's stores ask for passes `0` and the default `true`,
/// and the parcel-delete site at 435 passes `false`. The forced form
/// (`WindlightRefreshForced`, 290-316) is the scene's, for one presence; the
/// region's push group reaches it through the same spec's `forced`.
pub async fn windlight_refresh(
    frame: &TerrainFrame,
    caps: &CapsRegistry,
    environment: &Arc<Mutex<EnvironmentModule>>,
    interpolate: i32,
    for_region: bool,
) -> Result<RefreshReport, TerrainError> {
    // The block is a sync read of the stored row, so the lock is dropped
    // before the frame posts; only the two completions hold it across an
    // await.
    let light_share = {
        let module = environment.lock().await;
        module.make_light_share_data()
    };
    let caps = caps.clone();
    let sink_caps = caps.clone();
    let spec = RefreshSpec {
        forced: None,
        interpolate,
        for_region,
        caps: Arc::new(move |agent| viewer_caps(&caps, agent)),
        event_sink: refresh_sink(sink_caps),
        light_share,
    };
    frame.windlight_refresh(spec)?.wait().await
}

/// `ResetEnvironmentSettings`'s completion (250-257, then 256): the store
/// half P5.80c ported, then the refresh it asks for — `WindlightRefresh(0)`
/// with the pin's default `forRegion`. The observable is what the viewers
/// receive afterwards: `WindlightReset` for a region whose stored row the
/// reset just removed, and the walk's three branches for one that still has
/// a viewer registered for the light share.
///
/// The store is the module's own async method, and the environment's guard
/// is tokio's — Q5.80d switched the simulation's field for exactly this —
/// so this future holds the guard across the pool await and stays `Send`:
/// a consumer that spawns can await the completion whole. The pin's order
/// is the store's answer and then 256's refresh, with nothing between the
/// two reading the row.
///
/// The 252-253 guard is the completion's first answer: the pin's
/// `ResetEnvironmentSettings` returns before the store and 256's refresh,
/// so a disabled module neither walks nor sends. The guard is read under
/// the store's own lock — `enabled` cannot move while the lock is held,
/// because no other caller can take it — and a refused completion answers
/// the empty report, the walk that did not run.
pub async fn reset_environment(
    frame: &TerrainFrame,
    caps: &CapsRegistry,
    environment: &Arc<Mutex<EnvironmentModule>>,
    pool: &Pool,
    region_uuid: Uuid,
) -> Result<RefreshReport, TerrainError> {
    // 252-253 answers before the store and 256's refresh, so the guard is
    // read under the store's own lock: a disabled module neither walks nor
    // sends, and the empty report is the walk that did not run.
    let store_ran = {
        let mut module = environment.lock().await;
        if !module.enabled() {
            false
        } else {
            module.reset_environment_settings(pool, region_uuid).await;
            true
        }
    };
    if !store_ran {
        return Ok(RefreshReport::default());
    }
    windlight_refresh(frame, caps, environment, 0, true).await
}

/// `DeleteExtEnvironmentSettings`'s region completion (424-428): the region's
/// stored environment removed and then `WindlightRefresh(0)` with the pin's
/// default `forRegion`. This is the fifth of the module's store-then-refresh
/// pairs and the first whose store is the **null** one, so the row goes and the
/// walk answers `WindlightReset` — `MakeLightShareData` reads
/// [`EnvironmentModule::get_region_environment`], which the store has just
/// nulled (229-230), and the light share is null.
///
/// **No `Enabled` guard, and that is the pin's shape.** 426 calls
/// [`EnvironmentModule::store_on_region`] directly, which (222-248) reads no
/// guard, and 427 calls `WindlightRefresh` (259-288), which reads none either.
/// [`reset_environment`] above is the guarded form of the same two calls and is
/// *not* what 426-428 does: the pin's `ResetEnvironmentSettings` returns at
/// 252-253 before either, so a viewer that deletes a region environment on a
/// region whose `Cap_EnvironmentSettings` is not `localhost` still gets the row
/// removed and still gets the reset. The grant is what is gated — a viewer
/// reaches these handlers only through the module's `Enabled` check (76-92) —
/// so the guard's absence matters for a region whose configuration moved
/// between the grant and the delete.
///
/// The store is `store_on_region(pool, None)` — 226-231's null branch, which
/// removes the row of the module's own region and resets the version to `-1`.
/// It needs no clone and no second borrow the way [`store_region_environment`]
/// does, because there is no object to hand back.
///
/// The three arms are [`store_and_refresh`]'s and its reason is the same: the
/// pin's `StoreOnRegion` catches its own failure at 244-247 and 427's walk runs
/// regardless, so a region with no store configured or with a store that will
/// not open still pushes to its viewers and still answers, and the failure is
/// warned on the `tracing` registry rather than returned. What the no-store arm
/// cannot do is remove anything, so the module keeps the row it has and the
/// walk answers the environment rather than the reset; the pin has no such
/// configuration, so nothing observes the difference.
///
/// The pool is opened for this call and closed when the store answers, as the
/// environment worker's, the backup writer's and the terrain writer's are.
pub async fn delete_region_environment(
    frame: &TerrainFrame,
    caps: &CapsRegistry,
    environment: &Arc<Mutex<EnvironmentModule>>,
    store: Option<&ObjectStore>,
) -> Result<RefreshReport, TerrainError> {
    match store {
        None => tracing::warn!(
            "ferroan-region: no object store is configured, so the region \
             environment the viewer deleted was removed from the viewers but not \
             from the row"
        ),
        Some(store) => match open_pool(store).await {
            Err(error) => tracing::warn!(
                "ferroan-region: the region store would not open, so the region \
                 environment the viewer deleted was removed from the viewers but \
                 not from the row: {error}"
            ),
            Ok(pool) => {
                // 426: the null store, under the module's own lock, and the
                // guard is dropped before the walk locks it again.
                let mut module = environment.lock().await;
                module.store_on_region(&pool, None).await;
                drop(module);
                pool.close().await;
            }
        },
    }
    // 427: `WindlightRefresh(0)`, the pin's default `forRegion`.
    windlight_refresh(frame, caps, environment, 0, true).await
}

/// The two cap setters' region completion (Q569f): `StoreOnRegion(VEnv)` at
/// `EnvironmentModule.cs` 619 and 638 and `SetEnvironmentSettings`'s 779, each
/// followed by the `WindlightRefresh(0)` the pin runs at 630, 641 and 781 with
/// its default `forRegion`. This is the sixth of the module's store-then-refresh
/// pairs and the first whose stored object is **held by the caller rather than
/// read out of a slot**, which is what separates it from
/// [`store_region_environment`].
///
/// The object is the one the handler built: the seed 559 or 576 handed over, or
/// the `new ViewerEnvironment()` 636 and 776, with the request's own values
/// folded into it. [`EnvironmentModule::get_region_environment`] answers
/// `m_scene.RegionEnvironment ?? m_DefaultEnv` (1007-1010) and so would store
/// the **default** on a region whose row is empty, which is not what 617 does:
/// the pin's `StoreOnRegion` writes the object it was passed and assigns that
/// object to `m_scene.RegionEnvironment` at 239, and never reads either field.
/// [`store_region_environment`] exists for Q462's script setters precisely
/// because theirs mutate the object the getter answers; these two do not, and
/// passing the object in is the only shape that stores the right one. The
/// `from_default` sync that method carries is therefore absent here and its
/// absence is the pin's: 239 assigns one field and leaves `m_DefaultEnv` naming
/// what it named.
///
/// **No `Enabled` guard, for the reason [`delete_region_environment`] gives** —
/// `StoreOnRegion` (222-248) and `WindlightRefresh` (259-288) both read none,
/// and the grant is what the module's `Enabled` check (76-92) gates.
///
/// The three arms are [`delete_region_environment`]'s and its reason is the
/// same: the pin's `StoreOnRegion` catches its own failure at 244-247 and logs
/// it, the counter keeps whatever it reached before the throw (234-235 run at
/// 231, ahead of the write), and the caller's refresh runs regardless — so a
/// region with no store configured or with a store that will not open still
/// pushes to its viewers and still answers. What the no-store arm cannot do is
/// write the row, so the module keeps the environment it has and the walk
/// answers what was there before.
///
/// Unlike [`delete_region_environment`]'s null store, this one stores rather
/// than removes: the pin's two setters never call the null branch, and a null
/// here would be a `RemoveRegionEnvironmentSettings` no viewer asked for.
///
/// The pool is opened for this call and closed when the store answers, as the
/// environment worker's, the backup writer's and the terrain writer's are.
pub async fn store_cap_environment(
    frame: &TerrainFrame,
    caps: &CapsRegistry,
    environment: &SharedEnvironment,
    stored: ViewerEnvironment,
    store: Option<&ObjectStore>,
) -> Result<RefreshReport, TerrainError> {
    match store {
        None => tracing::warn!(
            "ferroan-region: no object store is configured, so the region \
             environment the viewer set was pushed to the viewers but not written \
             to the row"
        ),
        Some(store) => match open_pool(store).await {
            Err(error) => tracing::warn!(
                "ferroan-region: the region store would not open, so the region \
                 environment the viewer set was pushed to the viewers but not \
                 written to the row: {error}"
            ),
            Ok(pool) => {
                // 617, 639 and 774: the object the handler holds, under the
                // module's own lock, and the guard is dropped before the walk
                // locks it again. 235's version write lands in `stored` inside
                // the module and 239's assignment lands in the slot, so nothing
                // here needs to read either back.
                let mut module = environment.lock().await;
                let mut stored = stored;
                module.store_on_region(&pool, Some(&mut stored)).await;
                drop(module);
                pool.close().await;
            }
        },
    }
    // 630, 641 and 781: `WindlightRefresh(0)`, the pin's default `forRegion`.
    windlight_refresh(frame, caps, environment, 0, true).await
}

/// Q462's completion (P4.G7.10): the environment the two script setters just
/// mutated, stored as the region's and then the refresh they asked for —
/// `StoreOnRegion(env)` (`LSLSystemAPI.cs` 20951 and 20988) and
/// `WindlightRefresh(0)` (20952 and 20989) at Pin10 `7dbaf74dd6`. The store is
/// the module's own async method, so this is the fourth of the module's
/// store-then-refresh pairs and the first whose caller is a **script** rather
/// than a cap handler or an OSSL entry: the frame thread admits the job
/// (`Scene::admit_environment_store`, bounded by `region.environment-stores`)
/// and this runs it, because the store is a database round trip and the refresh's
/// spec carries two closures only the region can build.
///
/// **No `Enabled` guard, and that is the pin's shape and not an omission.**
/// [`reset_environment`] and [`from_light_share`] each read the guard first,
/// because the pin's `ResetEnvironmentSettings` (250-253) and `FromLightShare`
/// (320-321) return before their stores. `StoreOnRegion` (222-248) has no such
/// guard and neither has `WindlightRefresh` (259-288): the module's stores check
/// it and the two methods Q462's setters call do not, so a disabled module still
/// has its row written and still walks the region. A guard added here for
/// consistency with the two above would make a disabled region's `llSetEnvironment`
/// answer `ENV_OK` — which the pin does — and change nothing observable, while
/// quietly dropping the store the pin made. [docs/found/Q462.md](../../../docs/found/Q462.md)
/// records the asymmetry.
///
/// The object stored is the one the frame mutated, and the module chooses it:
/// `GetRegionEnvironment()` answers `m_scene.RegionEnvironment ?? m_DefaultEnv`
/// (1007-1010), the setters assign on that object in place, and
/// [`EnvironmentModule::store_region_environment`] stores whichever slot the
/// getter answers. The choice cannot be made here — the object is a field of
/// the same `self` the store borrows — so this hands the pool over and the
/// module does the rest.
///
/// The lock, the order and the `Send` shape are [`reset_environment`]'s: the
/// store answers under the guard, the guard is dropped, then the refresh runs.
/// `m_regionEnvVersion++`, `VEnv.version`, `m_framets = 0` and the failure log
/// (229-247) are the module's own `store_on_region`, which Q569c ported and
/// tested against a C# store; this adds only the choice of object and the walk.
///
/// The refresh runs whether or not the store succeeded, because that is the
/// pin's shape and not an oversight. 20949-20952 gate both calls on `changed`
/// and on nothing else; `StoreOnRegion` catches its own failure at 244-247,
/// logs it and returns normally, so 20952's `WindlightRefresh(0)` runs after a
/// store that threw. [`reset_environment`] differs there because the pin's
/// `ResetEnvironmentSettings` returns *before* its refresh on a disabled module
/// (252-253) and not because a refresh follows a successful store. `changed` is
/// what made the frame admit the job in the first place, so nothing here can
/// decide the refresh was not asked for.
pub async fn store_region_environment(
    frame: &TerrainFrame,
    caps: &CapsRegistry,
    environment: &Arc<Mutex<EnvironmentModule>>,
    pool: &Pool,
) -> Result<RefreshReport, TerrainError> {
    {
        let mut module = environment.lock().await;
        module.store_region_environment(pool).await;
    }
    // 20952 and 20989: `WindlightRefresh(0)`, the pin's default `forRegion`.
    windlight_refresh(frame, caps, environment, 0, true).await
}

/// Q462's region worker: the frame's environment-store queue and
/// [`store_region_environment`], one task, spawned once at startup and aborted
/// with the region's other drives.
///
/// The queue is the frame's own and bounded by `region.environment-stores`, and
/// the worker takes it here and once, as the write worker takes the frame's
/// settings-save queue. It is a **second task rather than a third leg of that
/// worker**, which is the one difference from Q803 and the reason is the handles:
/// the write worker holds an `ObjectStore` and a region uuid and drains
/// `RegionWriteJob`s, while this one holds the environment's module and the
/// region's `CapsRegistry`. Folding the leg into it would mean passing both into
/// `region_info_write.rs`, whose eight test callers and whose source-structure
/// witness over `stage_estate` would then be about a module they do not describe,
/// and it would serialise a script-driven store behind a viewer's estate write,
/// which nothing in the pin does — `StoreOnRegion` (222-248) runs on the script's
/// own call and waits for no other writer.
///
/// A job admitted while `store` is `None`, or while the pool will not open, still
/// gets the walk: the pin's `StoreOnRegion` catches its own failure at 244-247
/// and 20952's refresh runs regardless, so a region with no store configured
/// pushes what the script changed to its viewers and answers `Ok`. The failure is
/// warned on the `tracing` registry and not returned, for the same reason the
/// pin's is logged and moved past.
///
/// The task ends when the queue closes, which is when the frame's scene — the
/// only holder of the sender — is dropped, and the region's shutdown aborts it
/// first so a walk in flight cannot outlive the frame it walks.
pub fn spawn_environment_store_worker(
    frame: Arc<TerrainFrame>,
    caps: CapsRegistry,
    environment: SharedEnvironment,
    mut inbox: tokio::sync::mpsc::Receiver<EnvironmentStoreJob>,
    store: Option<ObjectStore>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        while let Some(job) = inbox.recv().await {
            let outcome = store_and_refresh(&frame, &caps, &environment, store.as_ref()).await;
            if let Err(error) = &outcome {
                tracing::warn!("ferroan-region: the environment store failed: {error}");
            }
            if let Some(done) = job.done {
                let _ = done.send(outcome);
            }
        }
    })
}

/// One job end to end: the store, then the walk, in the pin's order.
async fn store_and_refresh(
    frame: &TerrainFrame,
    caps: &CapsRegistry,
    environment: &SharedEnvironment,
    store: Option<&ObjectStore>,
) -> Result<(), String> {
    let Some(store) = store else {
        tracing::warn!(
            "ferroan-region: no object store is configured, so the region \
             environment the script changed was pushed to the viewers but not \
             stored"
        );
        return walk_only(frame, caps, environment).await;
    };
    let pool = match open_pool(store).await {
        Ok(pool) => pool,
        Err(error) => {
            tracing::warn!(
                "ferroan-region: the region store would not open, so the region \
                 environment the script changed was pushed to the viewers but not \
                 stored: {error}"
            );
            return walk_only(frame, caps, environment).await;
        }
    };
    let outcome = store_region_environment(frame, caps, environment, &pool)
        .await
        .map(|_| ())
        .map_err(|error| error.to_string());
    // The pool is closed whatever the walk answered, as the backup writer's and
    // the terrain writer's are.
    pool.close().await;
    outcome
}

/// The walk alone, for the two arms above where the store could not run. The
/// refresh is the same `WindlightRefresh(0)` 20952 and 20989 ask for.
async fn walk_only(
    frame: &TerrainFrame,
    caps: &CapsRegistry,
    environment: &SharedEnvironment,
) -> Result<(), String> {
    windlight_refresh(frame, caps, environment, 0, true)
        .await
        .map(|_| ())
        .map_err(|error| error.to_string())
}

/// The region store as a pool, the three arms `terrain_save.rs`'s `save` makes
/// and the same per-job pool the backup writer's and the terrain writer's are:
/// opened for one job, closed when it answers, and never held across jobs.
async fn open_pool(store: &ObjectStore) -> Result<Pool, String> {
    let backend = match store.kind {
        ObjectStoreKind::Sqlite => Backend::Sqlite,
        ObjectStoreKind::Mysql => Backend::Mysql,
        ObjectStoreKind::Postgres => Backend::Postgres,
    };
    Pool::open(backend, &store.connection, &["RegionStore"])
        .await
        .map_err(|error| error.to_string())
}

/// `FromLightShare`'s completion (318-328): the legacy word stored as the
/// region environment, then the refresh 327 asks for. The refresh's block is
/// the stored row's — the word converted back through `ToLightShare` (330-348)
/// and written by `MakeLightShareData` — so a viewer with no light-share
/// caps receives the environment the script or cap handler just set, and the
/// report's counts are the walk's.
///
/// The lock, the order and the `Send` shape are
/// [`reset_environment`]'s: the store answers under the guard, then 327's
/// refresh runs. The 320-321 enabled guard answers here as 252-253 does
/// there: a disabled module's `FromLightShare` returns before the store
/// and 327's refresh, so the completion reads the guard under the store's
/// lock and a refused one answers the empty report.
pub async fn from_light_share(
    frame: &TerrainFrame,
    caps: &CapsRegistry,
    environment: &Arc<Mutex<EnvironmentModule>>,
    pool: &Pool,
    light_share: &RegionLightShareData,
) -> Result<RefreshReport, TerrainError> {
    // 320-321 answers before the store and 327's refresh, as 252-253 does
    // for the reset: the guard is read under the store's own lock, and the
    // empty report is the walk that did not run.
    let store_ran = {
        let mut module = environment.lock().await;
        if !module.enabled() {
            false
        } else {
            module.from_light_share(pool, light_share).await;
            true
        }
    };
    if !store_ran {
        return Ok(RefreshReport::default());
    }
    windlight_refresh(frame, caps, environment, 0, true).await
}

/// The fixture-backed store the completion tests open: a copy of the
/// region's own seed store, so the schema is the one `store_on_region`
/// writes. The copy lives in a temp dir that removes itself with the test.
#[cfg(test)]
fn copied_store() -> (ferroan_testkit::TempDir, String) {
    let dir = ferroan_testkit::TempDir::new("ferroan-region-light-share");
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures")
        .join("regionstore/objects.db");
    std::fs::copy(source, dir.path().join("store.db"))
        .unwrap_or_else(|error| panic!("the seed store copied: {error}"));
    let connection = format!(
        "Data Source={};Version=3",
        dir.path().join("store.db").display()
    );
    (dir, connection)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroan_scene::{
        AvatarLook, AvatarPacket, DeleteRights, Presence, ViewerLink, terse::ViewerFeed,
    };

    const REGION: Uuid = Uuid::from_u128(0x569d_0000_0000_4000_8000_0000_0000_00aa);
    const WL_AGENT: Uuid = Uuid::from_u128(0x569d_0000_0000_4000_8000_0000_0000_0001);
    const ADV_AGENT: Uuid = Uuid::from_u128(0x569d_0000_0000_4000_8000_0000_0000_0002);
    const LEGACY_AGENT: Uuid = Uuid::from_u128(0x569d_0000_0000_4000_8000_0000_0000_0003);
    const TPBR_AGENT: Uuid = Uuid::from_u128(0x569d_0000_0000_4000_8000_0000_0000_0004);

    /// An enabled module over the test region: `Initialise` on the stock
    /// config's cap value, as the region's loader runs it.
    fn module() -> EnvironmentModule {
        let mut module = EnvironmentModule::new(REGION, "Q569d seam".to_owned());
        module.initialise(Some("localhost"));
        assert!(module.enabled(), "the cap gate enables on localhost");
        module
    }

    /// A registry with the four test agents registered, as the login flow
    /// leaves them: no flags set, which is the pin's own state before a
    /// viewer's seed request answers.
    fn registry() -> CapsRegistry {
        let caps = CapsRegistry::new("http://127.0.0.1:9").unwrap();
        for agent in [WL_AGENT, ADV_AGENT, LEGACY_AGENT, TPBR_AGENT] {
            caps.register_agent(&format!("/CAPS/{}/0000/", agent.as_simple()), agent)
                .unwrap();
        }
        caps
    }

    /// One agent's flags set through the closure the seed handler runs for
    /// the names that viewer asked for.
    fn seed(caps: &CapsRegistry, agent: Uuid, seed: impl FnOnce(&ferroan_client::SeedFlags)) {
        seed(&caps.seed_flags(agent).unwrap());
    }

    /// Seat one viewer the way the login flow leaves it: a feed attached with
    /// an open circuit, and a root presence at the region's middle.
    ///
    /// The seat is `Arrive`, the door the login flow's own arrival runs.
    /// `Pose` — `post_login` — inserts a presence too, but flagged a child and
    /// with the actor clear until an arrival packet samples it (`frame.rs`
    /// 13944-13945, the two the `ScenePresence` constructor's 1185 leaves
    /// behind), and `is_child` is `child || !actor`, so a pose-seated presence
    /// is not a root the walk reaches.
    async fn seated(frame: &TerrainFrame, agent: Uuid) -> Arc<ViewerFeed> {
        let feed = frame.new_feed();
        let link = ViewerLink {
            rights: DeleteRights::default(),
            god: ferroan_scene::GodController::default(),
            feed: Arc::clone(&feed),
            seeds_sent: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            circuit_open: Arc::new(std::sync::atomic::AtomicBool::new(true)),
            look: Arc::new(AvatarLook {
                outfit: Default::default(),
                first_name: "Seam".to_string(),
                last_name: "Test".to_string(),
                title: String::new(),
                visual_params: Vec::new(),
                texture: Vec::new(),
                height: 1.9,
                hover: 0.0,
            }),
            teleport_flags: Arc::new(AtomicU32::new(1 << 7)),
        };
        frame.attach(agent, link).unwrap().wait().await.unwrap();
        let pose = Presence {
            position: [128.0, 128.0, 25.0],
            rotation: [0.0, 0.0, 0.0, 1.0],
            velocity: [0.0; 3],
            control_flags: 0,
            draw_distance: 255.0,
        };
        frame
            .arrive(agent, pose, [1.0, 0.0, 0.0])
            .unwrap()
            .wait()
            .await
            .unwrap();
        feed
    }

    /// The `GenericMessage` packets a feed holds, in queue order.
    fn generic_messages(feed: &ViewerFeed) -> Vec<ferroan_protocol::msgs::GenericMessage> {
        feed.take_avatar_packets(usize::MAX)
            .into_iter()
            .filter_map(|packet| match packet {
                AvatarPacket::GenericMessage(message) => Some(*message),
                _ => None,
            })
            .collect()
    }

    /// A frame with no map and no viewers, the shape the dispatch tests seat
    /// into.
    fn frame() -> Arc<TerrainFrame> {
        Arc::new(TerrainFrame::start_without_map().unwrap())
    }

    /// The latch is wired into the installed builder: `serve`'s builder
    /// closure notes it before it builds the packet, the way the pin latches
    /// while it sends. The Q621 wiring test reads the same file for the
    /// builder's own line; this reads it for the latch's, so a deletion of
    /// either line reddens a test.
    #[test]
    fn serve_notes_the_latch_inside_the_installed_builder() {
        let source = include_str!("startup.rs");
        let open = source
            .find("frame.set_handshake_builder(Arc::new(move |agent, terrain| {")
            .expect("the builder install");
        let close = source[open..]
            .find("})) {")
            .map(|at| open + at)
            .expect("the builder closure");
        let closure = &source[open..close];
        let note = closure
            .find("note_handshake_pbr(&handshake_caps, agent)")
            .expect("the closure notes the latch");
        let build = closure
            .find("terrain_handshake_for(&handshake_config, &handshake_caps, agent, terrain)")
            .expect("the closure builds the packet");
        assert!(
            note < build,
            "the latch is noted before the packet is built, as the pin latches \
             while it sends"
        );
    }

    /// The handshake latch (972-982): the viewer whose seed flags carry
    /// `CapsFlags.TPBR` latches the stored bit, one with no registration
    /// leaves it alone, and nothing here clears a latch that is already set.
    #[test]
    fn the_handshake_latch_stores_the_sent_tpbr_bit() {
        let caps = registry();
        seed(&caps, TPBR_AGENT, |flags| {
            flags.supports_terrain_pbr.store(true, Ordering::Release);
        });
        note_handshake_pbr(&caps, TPBR_AGENT);
        assert!(
            caps.seed_flags(TPBR_AGENT)
                .unwrap()
                .sent_tpbr
                .load(Ordering::Acquire),
            "the viewer the PBR terrain set was built for carries the bit"
        );
        note_handshake_pbr(&caps, LEGACY_AGENT);
        assert!(
            !caps
                .seed_flags(LEGACY_AGENT)
                .unwrap()
                .sent_tpbr
                .load(Ordering::Acquire),
            "a viewer that answered no terrain PBR caps does not"
        );
        let unregistered = caps.seed_flags(Uuid::from_u128(999));
        note_handshake_pbr(&caps, Uuid::from_u128(999));
        assert!(unregistered.is_none(), "no seed, no flags to latch");
        // Latch-only-true: a later handshake for a viewer whose flags no
        // longer carry TPBR leaves the bit set, as no pin path clears it.
        seed(&caps, TPBR_AGENT, |flags| {
            flags.supports_terrain_pbr.store(false, Ordering::Release);
        });
        note_handshake_pbr(&caps, TPBR_AGENT);
        assert!(
            caps.seed_flags(TPBR_AGENT)
                .unwrap()
                .sent_tpbr
                .load(Ordering::Acquire)
        );
    }

    /// The caps source: the registry's flags in the pin's `CapsFlags`
    /// positions, the sent bit from the latch, and the null cap's state for a
    /// viewer with no registration (13755's guard).
    #[test]
    fn the_caps_source_maps_the_registry_flags() {
        let caps = registry();
        seed(&caps, WL_AGENT, |flags| {
            flags.seeds_sent.store(true, Ordering::Release);
            flags.wl_env.store(true, Ordering::Release);
            flags.supports_pbr.store(true, Ordering::Release);
            flags.sent_tpbr.store(true, Ordering::Release);
        });
        let state = viewer_caps(&caps, WL_AGENT);
        assert_eq!(
            state.caps,
            Some(ViewerCapsBits {
                seeds_sent: true,
                object_anim: false,
                wl_env: true,
                adv_env: false,
                pbr: true,
                tpbr: false,
            })
        );
        assert!(state.sent_tpbr);
        let legacy = viewer_caps(&caps, LEGACY_AGENT);
        assert!(
            legacy.caps.is_some(),
            "a registration is a cap object, flags and all"
        );
        assert!(!legacy.sent_tpbr);
        let none = viewer_caps(&caps, Uuid::from_u128(999));
        assert_eq!(none, ViewerCapsState::none());
    }

    /// The sink's contract: the queue's own answer, true when it took the
    /// entry and false when it refused. The refusal the walk counts is the
    /// queue-closed and full cases `enqueue_for` answers; what the walk does
    /// with a `false` is the scene crate's
    /// `a_refused_enqueue_counts_and_the_walk_runs_on`.
    #[test]
    fn the_sink_answers_the_queues_own_answer() {
        let caps = registry();
        let sink = refresh_sink(caps.clone());
        assert!(sink(WL_AGENT, 1), "the open queue takes the entry");
        caps.clear_agent(WL_AGENT);
        assert!(
            !sink(WL_AGENT, 0),
            "the closed queue's refusal is the sink's false"
        );
    }

    /// The WLEnv branch end to end through the region's own sink: the
    /// dispatch leaves the pin's entry on the viewer's queue, byte for byte
    /// the encoding the client crate's builder produces, which is what the
    /// `EventQueueGet` poll returns (Q569d's closing list, first observable).
    #[tokio::test]
    async fn the_dispatch_puts_the_event_on_the_viewers_own_queue() {
        let frame = frame();
        seated(&frame, WL_AGENT).await;
        let caps = registry();
        seed(&caps, WL_AGENT, |flags| {
            flags.wl_env.store(true, Ordering::Release);
        });
        let environment = Arc::new(Mutex::new(module()));
        let report = windlight_refresh(&frame, &caps, &environment, 1, true)
            .await
            .unwrap();
        assert_eq!(report.walked, 1);
        assert_eq!(report.events, 1, "the sink took the entry");
        assert_eq!(report.events_refused, 0);
        assert_eq!(report.light_share, 0, "the event viewer gets no block");
        let queued = caps.queued_events(WL_AGENT).unwrap();
        assert_eq!(queued.len(), 1, "one element on the queue");
        let encoded = ferroan_llsd::to_xml_builder(&windlight_refresh_event(1));
        let expected = encoded[6..encoded.len() - 7].to_vec();
        assert_eq!(
            queued[0], expected,
            "the queued element is the entry the poll returns"
        );
    }

    /// The legacy branch's observable with no stored row: the walk answers
    /// `WindlightReset` (908-914's null arm), the reset send with the empty
    /// parameter list. The block the row makes is
    /// `the_from_light_share_completion_stores_then_refreshes`'s.
    #[tokio::test]
    async fn the_legacy_branch_answers_the_reset_for_a_null_environment() {
        let frame = frame();
        let feed = seated(&frame, LEGACY_AGENT).await;
        let caps = registry();
        let environment = Arc::new(Mutex::new(module()));
        let report = windlight_refresh(&frame, &caps, &environment, 0, true)
            .await
            .unwrap();
        assert_eq!(report.light_share_reset, 1);
        assert_eq!(report.light_share, 1);
        let messages = generic_messages(&feed);
        assert_eq!(messages.len(), 1);
        // The method field carries the pin writer's NUL, counted in the
        // length it returns (`LLClientView.cs` 1351-1352 through
        // `Util.cs` 3063-3067), so the reset arm's is 15 over 14 bytes.
        assert_eq!(messages[0].method_data.method, b"WindlightReset\0".to_vec());
        assert!(messages[0].param_list.is_empty());
    }

    /// The AdvEnv branch: the estate call is recorded as pending under P5.13b
    /// and nothing rides any wire, for a viewer the walk reaches with
    /// `forRegion` true.
    #[tokio::test]
    async fn the_advenv_branch_records_the_estate_call() {
        let frame = frame();
        let feed = seated(&frame, ADV_AGENT).await;
        let caps = registry();
        seed(&caps, ADV_AGENT, |flags| {
            flags.adv_env.store(true, Ordering::Release);
        });
        let environment = Arc::new(Mutex::new(module()));
        let report = windlight_refresh(&frame, &caps, &environment, 0, true)
            .await
            .unwrap();
        assert_eq!(report.walked, 1);
        assert_eq!(report.estate_pending, 1);
        assert_eq!(report.events, 0);
        assert_eq!(report.light_share, 0);
        assert!(generic_messages(&feed).is_empty());
    }

    /// The reset completion (250-257 then 256): the store removes the row and
    /// the refresh the viewers receive answers `WindlightReset`, in that
    /// order — a refresh that ran first would still carry the row's block.
    #[tokio::test]
    async fn the_reset_completion_stores_then_refreshes() {
        let (_dir, connection) = copied_store();
        let pool = Pool::open(ferroan_db::Backend::Sqlite, &connection, &["RegionStore"])
            .await
            .unwrap();
        let frame = frame();
        let feed = seated(&frame, LEGACY_AGENT).await;
        let caps = registry();
        let environment = Arc::new(Mutex::new(module()));
        // A stored row first, so the reset has something to remove.
        {
            let word = RegionLightShareData {
                sun_moon_position: 0.25,
                ..Default::default()
            };
            let mut module_guard = environment.lock().await;
            module_guard.from_light_share(&pool, &word).await;
        }
        assert!(
            environment.lock().await.region_environment().is_some(),
            "the row is stored before the reset"
        );
        let report = reset_environment(&frame, &caps, &environment, &pool, REGION)
            .await
            .unwrap();
        assert!(
            environment.lock().await.region_environment().is_none(),
            "250-257 removed the row"
        );
        assert_eq!(
            report.light_share_reset, 1,
            "256's refresh answered the reset"
        );
        let messages = generic_messages(&feed);
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].method_data.method, b"WindlightReset\0".to_vec());
        pool.close().await;
    }

    /// The `FromLightShare` completion (318-328): the word stored, then the
    /// refresh carrying the stored row's block — the word converted back
    /// through `ToLightShare` (330-348), not the one that went in, because
    /// 327's refresh reads the row back.
    #[tokio::test]
    async fn the_from_light_share_completion_stores_then_refreshes() {
        let (_dir, connection) = copied_store();
        let pool = Pool::open(ferroan_db::Backend::Sqlite, &connection, &["RegionStore"])
            .await
            .unwrap();
        let frame = frame();
        let feed = seated(&frame, LEGACY_AGENT).await;
        let caps = registry();
        let environment = Arc::new(Mutex::new(module()));
        let word = RegionLightShareData {
            sun_moon_position: 0.25,
            ..Default::default()
        };
        let report = from_light_share(&frame, &caps, &environment, &pool, &word)
            .await
            .unwrap();
        assert_eq!(report.light_share, 1);
        assert_eq!(report.light_share_reset, 0, "the row is there");
        let expected = {
            let module_guard = environment.lock().await;
            ferroan_scene::light_share::light_share_block(&module_guard.to_light_share()).to_vec()
        };
        let messages = generic_messages(&feed);
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].method_data.method, b"Windlight\0".to_vec());
        assert_eq!(messages[0].param_list.len(), 1);
        assert_eq!(messages[0].param_list[0].parameter, expected);
        pool.close().await;
    }

    /// A disabled module's two completions (252-253 and 320-321 answering
    /// before the store and the refresh): the guard is the pin's first
    /// word, so a refused completion walks nobody, sends nothing, stores
    /// nothing and answers the empty report — the walk that did not run.
    #[tokio::test]
    async fn the_disabled_module_completions_walk_nobody_and_send_nothing() {
        let (_dir, connection) = copied_store();
        let pool = Pool::open(ferroan_db::Backend::Sqlite, &connection, &["RegionStore"])
            .await
            .unwrap();
        let frame = frame();
        let feed = seated(&frame, LEGACY_AGENT).await;
        let caps = registry();
        let mut disabled = EnvironmentModule::new(REGION, "Q569d seam".to_owned());
        disabled.initialise(Some("localhost.example"));
        assert!(
            !disabled.enabled(),
            "the cap gate disables on another value"
        );
        let environment = Arc::new(Mutex::new(disabled));
        let report = reset_environment(&frame, &caps, &environment, &pool, REGION)
            .await
            .unwrap();
        assert_eq!(
            report,
            RefreshReport::default(),
            "252-253 answered before 256"
        );
        let report = from_light_share(
            &frame,
            &caps,
            &environment,
            &pool,
            &RegionLightShareData::default(),
        )
        .await
        .unwrap();
        assert_eq!(
            report,
            RefreshReport::default(),
            "320-321 answered before 327"
        );
        assert!(
            environment.lock().await.region_environment().is_none(),
            "neither store half ran"
        );
        assert!(
            generic_messages(&feed).is_empty(),
            "the disabled module sends nothing"
        );
        pool.close().await;
    }

    /// The module the two script setters mutate: `RegionLoaded`
    /// (`EnvironmentModule.cs` 118-210) ran with no store and no asset, so the
    /// default resolved through the null-asset branch to the fresh environment at
    /// 170 and `get_region_environment` answers it. This is the state a region with
    /// no stored row is in when a script calls `llSetEnvironment`, and the object
    /// the pin's 20910 takes, assigns on in place and hands to `StoreOnRegion`
    /// (20951) — so the store below takes the `m_DefaultEnv` half, which
    /// [docs/found/Q462.md](../../../docs/found/Q462.md)'s ninth bullet records as
    /// the state the pin's two fields end up naming the same object.
    async fn loaded_module() -> EnvironmentModule {
        let mut module = module();
        module
            .region_loaded(None, |_id: Uuid| std::future::ready(None::<Vec<u8>>))
            .await
            .expect("the load");
        module
    }

    /// Q462's completion (20951-20952 and 20988-20989): the environment the script
    /// setters mutated, stored as the region's and then walked, in the pin's order.
    /// The block the viewer receives is the stored row read back through
    /// `ToLightShare` (330-348), as `the_from_light_share_completion_stores_then_
    /// refreshes`'s is, and not the word that went in.
    #[tokio::test]
    async fn the_script_completion_stores_then_refreshes() {
        let (_dir, connection) = copied_store();
        let pool = Pool::open(Backend::Sqlite, &connection, &["RegionStore"])
            .await
            .unwrap();
        let frame = frame();
        let feed = seated(&frame, LEGACY_AGENT).await;
        let caps = registry();
        let environment = Arc::new(Mutex::new(loaded_module().await));
        let report = store_region_environment(&frame, &caps, &environment, &pool)
            .await
            .unwrap();
        assert_eq!(report.light_share, 1);
        assert_eq!(report.light_share_reset, 0, "the row is there");
        let expected = {
            let module_guard = environment.lock().await;
            ferroan_scene::light_share::light_share_block(&module_guard.to_light_share()).to_vec()
        };
        let messages = generic_messages(&feed);
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].method_data.method, b"Windlight\0".to_vec());
        assert_eq!(messages[0].param_list[0].parameter, expected);
        assert!(
            environment.lock().await.region_environment().is_some(),
            "20951 stored the row"
        );
        pool.close().await;
    }

    /// Q462's region worker end to end: a job on the queue the region takes once at
    /// startup (`startup.rs` 1769-1780), run by [`spawn_environment_store_worker`],
    /// stored, walked, and the caller's `done` answered.
    ///
    /// The queue is the test's own and not the frame's, and the reason is that the
    /// frame admits a job only from the two scene handlers, which need a parcel map
    /// and a part and are `crates/ferroan-scene`'s to build. The frame's own bound
    /// and its `region.environment-stores` readout are
    /// `the_store_queue_holds_four_and_refuses_the_fifth` in
    /// `crates/ferroan-scene/src/frame/tests/environment_replay.rs`, and the two
    /// halves meet at this receiver's type: `EnvironmentStoreJob` carries no payload
    /// but the caller's answer, so a job the test sends is the job the frame would
    /// have sent.
    #[tokio::test]
    async fn the_environment_store_worker_stores_walks_and_answers() {
        let (_dir, connection) = copied_store();
        let store = ObjectStore {
            connection: connection.clone(),
            kind: ObjectStoreKind::Sqlite,
        };
        let frame = frame();
        let feed = seated(&frame, LEGACY_AGENT).await;
        let caps = registry();
        let environment = Arc::new(Mutex::new(loaded_module().await));
        let (tx, rx) = tokio::sync::mpsc::channel(ferroan_scene::ENVIRONMENT_STORE_JOBS);
        let worker = spawn_environment_store_worker(
            Arc::clone(&frame),
            caps,
            Arc::clone(&environment),
            rx,
            Some(store),
        );
        let (done_tx, done) = tokio::sync::oneshot::channel();
        tx.send(EnvironmentStoreJob {
            done: Some(done_tx),
        })
        .await
        .unwrap();
        let outcome = done.await.expect("the worker answers the job");
        assert!(
            outcome.is_ok(),
            "the store and the walk answered an error: {outcome:?}"
        );
        assert!(
            environment.lock().await.region_environment().is_some(),
            "the job stored the row"
        );
        assert_eq!(
            generic_messages(&feed).len(),
            1,
            "20952's refresh reached the seated viewer"
        );
        // The task ends when the queue closes, which is when the frame's scene —
        // the only holder of the sender — is dropped.
        drop(tx);
        worker.await.expect("the worker ends with the queue");
    }

    /// The worker's arm where the store could not run: a region with no object store
    /// configured still gets the walk and still answers `Ok`, because the pin's
    /// `StoreOnRegion` catches its own failure at 244-247 and 20952's
    /// `WindlightRefresh(0)` runs regardless. A worker that answered `Err` before
    /// the walk would send the viewers nothing where the pin sends them the current
    /// environment, which is the divergence [docs/found/Q462.md]'s eighth bullet
    /// records rather than reproduces.
    #[tokio::test]
    async fn the_environment_store_worker_walks_with_no_store_configured() {
        let frame = frame();
        let feed = seated(&frame, LEGACY_AGENT).await;
        let caps = registry();
        let environment = Arc::new(Mutex::new(loaded_module().await));
        let (tx, rx) = tokio::sync::mpsc::channel(ferroan_scene::ENVIRONMENT_STORE_JOBS);
        let worker = spawn_environment_store_worker(
            Arc::clone(&frame),
            caps,
            Arc::clone(&environment),
            rx,
            None,
        );
        let (done_tx, done) = tokio::sync::oneshot::channel();
        tx.send(EnvironmentStoreJob {
            done: Some(done_tx),
        })
        .await
        .unwrap();
        let outcome = done.await.expect("the worker answers the job");
        assert!(
            outcome.is_ok(),
            "no store is not a failure the script sees: {outcome:?}"
        );
        assert!(
            environment.lock().await.region_environment().is_none(),
            "nothing was stored, which is the arm's whole point"
        );
        assert_eq!(
            generic_messages(&feed).len(),
            1,
            "the walk ran whatever the store did"
        );
        drop(tx);
        worker.await.expect("the worker ends with the queue");
    }

    /// The worker's second arm where the store could not run, and the one this
    /// crate had no test for: a store that IS configured and whose pool will not
    /// open. [`ferroan_db::Pool::open`] runs with `create_if_missing(false)`
    /// (`crates/ferroan-db/src/connect.rs` 143-151), so a connection naming a
    /// directory that is not there answers the connect error and creates nothing
    /// behind the test's back — the operator condition the pin's catch at
    /// 244-247 exists for, a region store whose file or volume went away under a
    /// running region.
    ///
    /// The arm's whole point is that the script's change still reaches the
    /// viewers: [`spawn_environment_store_worker`]'s doc (311-316) says a job
    /// admitted while the pool will not open "still gets the walk" and answers
    /// `Ok`, because 20952's `WindlightRefresh(0)` runs regardless, and
    /// `crates/ferroan-region/entries/light-share-push.md` states the same for
    /// both arms together. Neither is witnessed elsewhere: the crate's other
    /// worker test configures a store that opens, and this one configures none,
    /// so answering `Err` before the walk or skipping the walk altogether left
    /// every test in the crate green — measured, not assumed, by mutating this
    /// arm's `return walk_only(..)` to `return Ok(())` and running the two
    /// worker tests. The three assertions below are the arm's only witness.
    #[tokio::test]
    async fn the_environment_store_worker_walks_when_the_pool_will_not_open() {
        let dir = ferroan_testkit::TempDir::new("ferroan-region-light-share");
        let store = ObjectStore {
            // A directory under the temp dir that is never created, so the
            // connect fails and nothing is written.
            connection: format!(
                "Data Source={};Version=3",
                dir.path().join("no-such-dir").join("store.db").display()
            ),
            kind: ObjectStoreKind::Sqlite,
        };
        let frame = frame();
        let feed = seated(&frame, LEGACY_AGENT).await;
        let caps = registry();
        let environment = Arc::new(Mutex::new(loaded_module().await));
        let (tx, rx) = tokio::sync::mpsc::channel(ferroan_scene::ENVIRONMENT_STORE_JOBS);
        let worker = spawn_environment_store_worker(
            Arc::clone(&frame),
            caps,
            Arc::clone(&environment),
            rx,
            Some(store),
        );
        let (done_tx, done) = tokio::sync::oneshot::channel();
        tx.send(EnvironmentStoreJob {
            done: Some(done_tx),
        })
        .await
        .unwrap();
        let outcome = done.await.expect("the worker answers the job");
        assert!(
            outcome.is_ok(),
            "a store that will not open is not a failure the script sees: {outcome:?}"
        );
        assert!(
            environment.lock().await.region_environment().is_none(),
            "no row could be stored, which is the arm's whole point"
        );
        assert_eq!(
            generic_messages(&feed).len(),
            1,
            "20952's refresh reached the seated viewer whatever the store did"
        );
        drop(tx);
        worker.await.expect("the worker ends with the queue");
    }
}
