// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The bound the dynamic-texture path adds where the pin caps nothing
//! (Q604): the updater registry's eviction and its readout. The asset
//! store's own bound carries its unit test in
//! `crate::dynamic_texture::tests`, and the recording's replay of the
//! module's answers is `dynamic_texture_replay.rs` beside this file.

use super::*;

use crate::dynamic_texture::{
    DynamicTextureAnswer, DynamicTextureBody, DynamicTextureRequest, MAX_DYNAMIC_UPDATERS,
};
use ferroan_diag::DYNAMIC_UPDATERS;
use uuid::Uuid;

/// The limit-readout line a bound leaves, as the crate's other diag tests
/// read it: the counter for one id and action, before and after.
fn hits(id: &str, action: &str) -> u64 {
    let prefix = format!("ferroan_limit_hits_total{{limit=\"{id}\",action=\"{action}\"}} ");
    ferroan_diag::metrics()
        .lines()
        .find_map(|line| line.strip_prefix(&prefix)?.parse().ok())
        .unwrap_or(0)
}

/// The pin's `Updaters` dictionary (DynamicTextureModule.cs 70) grows
/// without bound, and a "vector" URL request never removes its entry —
/// `AsyncConvertUrl` (VectorRenderModule.cs 140-143) does nothing, so
/// `ReturnData`, the dictionary's only reader, never fires. Ferroan bounds
/// the registry at [`MAX_DYNAMIC_UPDATERS`], evicting the oldest
/// registration, and reports the eviction under
/// [`region.dynamic-updaters`](../../../../../docs/LIMITS.md). A URL request
/// answers the zero at every step, so the registry is the only state the
/// loop leaves — and the bound the only observable the loop can carry.
#[test]
fn the_updater_registry_stays_at_its_bound_and_reports_the_eviction() {
    // The bound as a literal, and the constant against it: the test pins
    // the documented number, so loosening the constant reddens this test
    // instead of scaling the loop and the assertions together with it.
    // [`region.dynamic-updaters`](../../../../../docs/LIMITS.md) names the
    // same 64.
    const BOUND: usize = 64;
    assert_eq!(
        MAX_DYNAMIC_UPDATERS, BOUND,
        "the registry's bound is the documented one"
    );
    let mut scene = bare_scene();
    let before = hits(DYNAMIC_UPDATERS, "drop");
    let mut oldest = None;
    for index in 0..=BOUND {
        let request = DynamicTextureRequest {
            prim: Uuid::from_u128(1),
            content_type: "vector".to_owned(),
            body: DynamicTextureBody::Url("http://127.0.0.1:9/x.png".to_owned()),
            extra_params: String::new(),
            blend: false,
            alpha: 255,
            disp: 3,
            face: -1,
        };
        match scene.dynamic_texture_add(&request) {
            DynamicTextureAnswer::Id { asset, chat } => {
                assert_eq!(asset, Uuid::nil(), "the URL request answers the zero");
                assert!(chat.is_none(), "the URL request writes no chat");
            }
            other => panic!("the URL request answered {other:?}"),
        }
        if index == 0 {
            oldest = scene.dynamic_updaters.keys().copied().next();
            assert!(
                oldest.is_some(),
                "the first registration is in the registry"
            );
        }
    }
    assert_eq!(
        scene.dynamic_updaters.len(),
        BOUND,
        "the registry holds the bound after bound plus one requests"
    );
    assert!(
        !scene
            .dynamic_updaters
            .contains_key(&oldest.expect("the first registration")),
        "the oldest registration left"
    );
    assert_eq!(
        hits(DYNAMIC_UPDATERS, "drop"),
        before + 1,
        "the eviction reports exactly once"
    );
}
