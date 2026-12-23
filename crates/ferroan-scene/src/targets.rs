// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// Source: OpenSim-Tranquillity at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`
// (`docs/REFERENCES.md`), `Source/OpenSim.Region.Framework/Scenes/SceneObjectGroup.cs`
// 161-175 (the two waypoint records), 562-564 (the three registries),
// 6264-6314 (`RegisterRotTargetWaypoint`, `UnRegisterRotTargetWaypoint`),
// 6316-6387 (`RegisterTargetWaypoint`, `UnregisterTargetWaypoint`,
// `RemoveScriptTargets`), 6389-6479 (`CheckAtTargets`), 3090-3116 (the
// event-mask clear); `Source/OpenSim.Region.Framework/Scenes/SceneBase.cs`
// 104 and 290-298 (`AllocateIntId` over the counter `AllocateLocalId` shares);
// `Source/OpenSim.Region.Framework/Scenes/Scene.cs` 1832 and 2048-2082 (the
// per-frame walk over `m_groupsWithTargets`); `Source/Phlox.ScriptEngine/LSLSystemAPI.cs`
// 11176-11202 (the four LSL bodies) and 807-839 (`ReleaseScriptResources`,
// which touches none of them). D124 makes the Phlox body the reference.
//
// The arithmetic here is a transcription of `CheckAtTargets`'s two comparisons,
// not a port of a library: a squared distance against a squared tolerance, and
// `2 * acos(dot)` with the pin's own two branches. Both are written at the
// reference's own shape so the bits the recording carries are the pin's.

//! Q466's target registries and their check: the four LSL target functions'
//! stored state and the per-frame comparison that raises the four events.
//!
//! The pin keeps three dictionaries on the `SceneObjectGroup`, not on the
//! `SceneObjectPart` (`SceneObjectGroup.cs` 562-564): `m_targets`, a
//! `Dictionary<int, scriptPosTarget>`, `m_rotTargets`, a
//! `Dictionary<int, scriptRotTarget>`, and `m_targetsByScript`, a
//! `Dictionary<UUID, List<int>>` of the handles one script holds. A child
//! prim's script puts its target on the whole linkset, keyed by the script's
//! item id, and the check always reads the **root** part's pose
//! (`SceneObjectGroup.cs` 6396 and 6438), so a child's own offset is
//! irrelevant. [`TargetRegistries`] is those three, keyed by the root's local
//! id in the stored scene's runtime overlay.
//!
//! Three of the pin's shapes are load-bearing and each is kept here rather
//! than smoothed over:
//!
//! - **The registries enumerate in slot order with a freed slot reused
//!   last-in-first-out — witnessed once by the pin's recording, in the one
//!   section that removes and refills: `720004 720003`, the survivor left where
//!   it stood (`fixtures/script-oracle/targets.txt` 69).** `CheckAtTargets`
//!   iterates `m_targets.Values` (6399) and `m_rotTargets.Values` (6441) and
//!   posts in that order, so a remove followed by a re-register changes the
//!   order; [`TargetRegistries`] keeps a slot vector and a LIFO free list.
//! - **The handle list is a `List<int>`, so its `RemoveAt(0)` shifts.** The
//!   eight-cap eviction takes `handles[0]`, the oldest, and the list's own
//!   order is insertion order with no holes.
//! - **The two kinds' tolerances are stored differently.** The position kind
//!   stores `tolerance * tolerance` (6322) and compares a squared distance
//!   against it (6401); the rotation kind stores the tolerance raw in radians
//!   (6270) and compares an angle against it (6448). A negative position
//!   tolerance therefore behaves as its own square while a negative rotation
//!   tolerance can never be satisfied, because the angle is never negative.
//!
//! The check raises its posts in the pin's own order: every reached position
//! target (6415-6422), then one `not_at_target` per script that missed and
//! reached nothing (6424-6430, the pin's `HashSet<UUID>` deduplicating per
//! script per frame), then the two rotation kinds (6462-6477). A script that
//! reached at least one target cancels its own `not_at_target` in the same
//! frame (6405). The pin's `not_at_*` iteration is a `HashSet<UUID>`'s and its
//! order is unspecified, so a recording that carried more than one missing
//! script would be recording hash order; this module keeps the pin's set and
//! reports its members in first-missed order, and
//! [docs/found/Q466.md](../../../docs/found/Q466.md) carries the divergence.

use crate::stored_scene::{PosTarget, RotTarget};
use uuid::Uuid;

/// The pin's per-script handle cap: eight handles, shared between the position
/// and the rotation registries, the oldest evicted silently at the ninth
/// (`SceneObjectGroup.cs` 6279 and 6331). Ferroan's own readout of the
/// eviction rides `script.targets-per-script`; the pin evicts without telling
/// the script, which learns its handle died only by calling `llTargetRemove`
/// on it and getting nothing back.
pub const TARGETS_PER_SCRIPT: usize = 8;

/// One root's three registries (Q466): the pin's `m_targets`, `m_rotTargets`
/// and `m_targetsByScript`.
///
/// The two waypoint vectors are slot vectors, not append vectors: a slot the
/// pin's `Dictionary.Remove` frees is reused by the next `Add`, last freed
/// first, and enumeration walks the slots in index order skipping the empty
/// ones. That is the order `CheckAtTargets` iterates and therefore the order
/// the `at_target` and `at_rot_target` posts fire in.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TargetRegistries {
    /// The pin's `m_targets`, `Dictionary<int, scriptPosTarget>` (562).
    pos_slots: Vec<Option<PosTarget>>,
    /// The pin's `m_rotTargets`, `Dictionary<int, scriptRotTarget>` (563).
    rot_slots: Vec<Option<RotTarget>>,
    /// The pin's `m_targetsByScript`, `Dictionary<UUID, List<int>>` (564): one
    /// handle list per script, in insertion order, both kinds drawing on the
    /// one pool of [`TARGETS_PER_SCRIPT`]. A vec of pairs because the pin's own
    /// enumeration order of the dictionary is never observed — only its
    /// membership and each list's order are.
    by_script: Vec<(Uuid, Vec<i32>)>,
    /// The `.NET` free lists: the indices `Remove` emptied, most recent last so
    /// the next `Add` reuses it first.
    pos_free: Vec<usize>,
    rot_free: Vec<usize>,
}

/// What one registration answered, and what the cap made of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Registered {
    /// The handle the registration answers.
    pub handle: i32,
    /// True when this registration evicted the script's oldest handle to make
    /// room: the cap being hit, which `script.targets-per-script` reports and
    /// the pin does not.
    pub evicted: bool,
    /// The handle the eviction dropped, when one was dropped.
    pub dropped: Option<i32>,
}

impl TargetRegistries {
    /// An empty registry pair, the pin's three fresh dictionaries.
    ///
    /// The library build does not reach this: the stored scene builds a root's
    /// pair through `Default`'s `or_default`, and this crate's tests build one
    /// directly. The attribute is the shape `prim_flags.rs` 688 and
    /// `controls.rs` 86-98 set for an item the two builds reach differently.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn new() -> Self {
        Self::default()
    }

    /// True for the pin's `m_targets.Count == 0 && m_rotTargets.Count == 0`
    /// (6364 and 6311), the test that takes a group out of the scene's walk.
    pub fn is_empty(&self) -> bool {
        !self.pos_slots.iter().any(Option::is_some) && !self.rot_slots.iter().any(Option::is_some)
    }

    /// The number of live position waypoints, `m_targets.Count` (6391).
    pub fn pos_len(&self) -> usize {
        self.pos_slots.iter().filter(|slot| slot.is_some()).count()
    }

    /// The number of live rotation waypoints, `m_rotTargets.Count` (6433).
    pub fn rot_len(&self) -> usize {
        self.rot_slots.iter().filter(|slot| slot.is_some()).count()
    }

    /// The live position waypoints in the order the check iterates them
    /// (`m_targets.Values`, 6399).
    pub fn pos(&self) -> Vec<&PosTarget> {
        self.pos_slots
            .iter()
            .filter_map(|slot| slot.as_ref())
            .collect()
    }

    /// The live rotation waypoints in the order the check iterates them
    /// (`m_rotTargets.Values`, 6441).
    pub fn rot(&self) -> Vec<&RotTarget> {
        self.rot_slots
            .iter()
            .filter_map(|slot| slot.as_ref())
            .collect()
    }

    /// Every live waypoint's handle in enumeration order, the position registry
    /// first and then the rotation — the two lines the recording's state
    /// carries, and the order the check posts in.
    ///
    /// The library build does not reach this, as [`Self::new`] does not: the
    /// walk posts and the recording reads the pin's own properties back, and
    /// this crate's tests read the pair through it.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn handles(&self) -> (Vec<i32>, Vec<i32>) {
        (
            self.pos().into_iter().map(|target| target.handle).collect(),
            self.rot().into_iter().map(|target| target.handle).collect(),
        )
    }

    /// The pin's `RegisterTargetWaypoint` (6316-6347), the position kind: the
    /// tolerance stored squared, the script's shared handle list grown under
    /// the eight cap with the oldest evicted, and the waypoint stored.
    ///
    /// `handle` is the number the region's one id allocator answered —
    /// `SceneBase.AllocateIntId` (295-298), the counter `AllocateLocalId`
    /// shares — so the handles interleave with the prims' local ids exactly as
    /// the pin's do.
    pub fn register_pos(
        &mut self,
        script: Uuid,
        target: [f32; 3],
        tolerance: f32,
        handle: i32,
    ) -> Registered {
        let (evicted, dropped) = self.make_room(script, handle, false);
        let waypoint = PosTarget {
            handle,
            target,
            // 6322: `tolerance * tolerance`. A negative tolerance becomes its
            // own square here, so `llTarget(p, -2.0)` is bit-identical to
            // `llTarget(p, 2.0)`.
            tolerance_sq: tolerance * tolerance,
            script: Some(script),
        };
        self.put_pos(waypoint);
        Registered {
            handle,
            evicted,
            dropped,
        }
    }

    /// The pin's `RegisterRotTargetWaypoint` (6264-6295), the rotation kind:
    /// the tolerance stored **raw in radians** (6270), the same shared handle
    /// list and cap.
    pub fn register_rot(
        &mut self,
        script: Uuid,
        target: [f32; 4],
        tolerance: f32,
        handle: i32,
    ) -> Registered {
        let (evicted, dropped) = self.make_room(script, handle, true);
        let waypoint = RotTarget {
            handle,
            target,
            tolerance,
            script: Some(script),
        };
        self.put_rot(waypoint);
        Registered {
            handle,
            evicted,
            dropped,
        }
    }

    /// Make room under the eight cap for one more handle of `script`, which is
    /// the pin's `handles.Count >= 8` branch (6279-6286 and 6331-6338). Returns
    /// whether the cap was hit and the handle it dropped.
    ///
    /// The dropped handle is the script's own oldest, and it is removed from
    /// the registry the kind's own branch tries first: the rotation kind tries
    /// `m_rotTargets` and falls back to `m_targets` (6283-6285), the position
    /// kind the other way round (6333-6336). A handle in neither registry —
    /// which the pin's event-mask clear can leave, it emptying the two
    /// dictionaries without emptying this list (3094-3101, 3108-3115) — is
    /// dropped from the list alone, exactly as the pin's two failed `Remove`s
    /// do nothing.
    fn make_room(&mut self, script: Uuid, handle: i32, rot: bool) -> (bool, Option<i32>) {
        if !self.by_script.iter().any(|(owner, _)| *owner == script) {
            self.by_script.push((script, vec![handle]));
            return (false, None);
        }
        let full = self
            .by_script
            .iter()
            .find(|(owner, _)| *owner == script)
            .is_some_and(|(_, handles)| handles.len() >= TARGETS_PER_SCRIPT);
        let dropped = if full {
            let Some((_, handles)) = self
                .by_script
                .iter_mut()
                .find(|(owner, _)| *owner == script)
            else {
                return (false, None);
            };
            let todel = handles.remove(0);
            if rot {
                if self.take_rot(todel).is_none() {
                    self.take_pos(todel);
                }
            } else if self.take_pos(todel).is_none() {
                self.take_rot(todel);
            }
            Some(todel)
        } else {
            None
        };
        if let Some((_, handles)) = self
            .by_script
            .iter_mut()
            .find(|(owner, _)| *owner == script)
        {
            handles.push(handle);
        }
        (dropped.is_some(), dropped)
    }

    /// The pin's `UnregisterTargetWaypoint` (6349-6367), the position kind: a
    /// handle the registry does not hold removes nothing, the script's entry
    /// leaves the shared list, and the list's own entry vanishes with it when
    /// the last handle goes.
    pub fn unregister_pos(&mut self, handle: i32) -> bool {
        let script = self.take_pos(handle).map(|waypoint| waypoint.script);
        let Some(Some(script)) = script else {
            // A handle the position registry does not hold: the pin's
            // `TryGetValue` fails and nothing is removed (6353). The rotation
            // registry is never consulted, so a rotation handle passed here is
            // a no-op too.
            return false;
        };
        self.drop_from_script(script, handle);
        true
    }

    /// The pin's `UnRegisterRotTargetWaypoint` (6297-6314), the rotation kind:
    /// the mirror image.
    pub fn unregister_rot(&mut self, handle: i32) -> bool {
        let script = self.take_rot(handle).map(|waypoint| waypoint.script);
        let Some(Some(script)) = script else {
            return false;
        };
        self.drop_from_script(script, handle);
        true
    }

    /// Take one handle out of a script's shared list, and the list's own entry
    /// with it when the last goes (6355-6359, 6303-6307).
    fn drop_from_script(&mut self, script: Uuid, handle: i32) {
        let Some((_, handles)) = self
            .by_script
            .iter_mut()
            .find(|(owner, _)| *owner == script)
        else {
            return;
        };
        handles.retain(|held| *held != handle);
        if handles.is_empty() {
            self.by_script.retain(|(owner, _)| *owner != script);
        }
    }

    /// The pin's `RemoveScriptTargets` (6369-6387): every handle the script
    /// holds leaves both registries and its list entry goes. The pin also takes
    /// the group out of the scene's walk here, unconditionally and outside the
    /// `if` (6385), so a script leaving can stop the check for another
    /// script's surviving targets on the same object; the caller's walk
    /// membership shows that, and [`Self::is_empty`] is what re-admits it.
    ///
    /// The library build does not reach this: its one caller is
    /// `StoredScene::remove_script_targets`, which nothing calls yet, and §4 of
    /// [docs/found/Q466.md](../../../docs/found/Q466.md) records why.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn remove_script(&mut self, script: Uuid) {
        let Some((_, handles)) = self.by_script.iter().find(|(owner, _)| *owner == script) else {
            return;
        };
        let handles = handles.clone();
        for handle in handles {
            self.take_pos(handle);
            self.take_rot(handle);
        }
        self.by_script.retain(|(owner, _)| *owner != script);
    }

    /// The pin's event-mask clear (3094-3101 and 3108-3115): when the object's
    /// scripts between them advertise neither of a kind's two events, that
    /// kind's whole registry is emptied for **every** script on the object.
    /// The pin leaves `m_targetsByScript` standing and so does this — the stale
    /// handle lists are the pin's own accounting hole, and a registration
    /// after a clear sees them: its cap counts handles that are in no registry.
    ///
    /// The two free lists go with it, as .NET's `Dictionary.Clear` resets
    /// `_freeList` and `_freeCount` rather than leaving reusable slots behind:
    /// a registration after the clear appends at the front of the emptied
    /// registry, which is the order the next check iterates.
    ///
    /// The library build does not reach this, as [`Self::remove_script`] does
    /// not: its one caller is `StoredScene::clear_target_kind`, and §4 of
    /// [docs/found/Q466.md](../../../docs/found/Q466.md) records why.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn clear_kind(&mut self, rot: bool) {
        if rot {
            self.rot_slots.clear();
            self.rot_free.clear();
        } else {
            self.pos_slots.clear();
            self.pos_free.clear();
        }
    }

    fn put_pos(&mut self, waypoint: PosTarget) {
        match self.pos_free.pop() {
            Some(index) if index < self.pos_slots.len() => self.pos_slots[index] = Some(waypoint),
            _ => self.pos_slots.push(Some(waypoint)),
        }
    }

    fn put_rot(&mut self, waypoint: RotTarget) {
        match self.rot_free.pop() {
            Some(index) if index < self.rot_slots.len() => self.rot_slots[index] = Some(waypoint),
            _ => self.rot_slots.push(Some(waypoint)),
        }
    }

    fn take_pos(&mut self, handle: i32) -> Option<PosTarget> {
        let index = self
            .pos_slots
            .iter()
            .position(|slot| slot.as_ref().is_some_and(|held| held.handle == handle))?;
        let taken = self.pos_slots[index].take();
        self.pos_free.push(index);
        taken
    }

    fn take_rot(&mut self, handle: i32) -> Option<RotTarget> {
        let index = self
            .rot_slots
            .iter()
            .position(|slot| slot.as_ref().is_some_and(|held| held.handle == handle))?;
        let taken = self.rot_slots[index].take();
        self.rot_free.push(index);
        taken
    }
}

/// One post the check raises, in the order the pin raises them.
///
/// The four variants are the pin's four triggers (`EventManager.cs` 2360, 2381,
/// 2402 and 2423) and the arguments are the ones each post carries: the handle,
/// the stored waypoint and the group's current pose for the two `at` kinds, and
/// the script alone for the two `not_at` kinds. No avatar or key argument exists
/// on any of the four.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TargetHit {
    /// `at_target(integer tnum, vector targetpos, vector ourpos)`.
    At {
        script: Uuid,
        handle: i32,
        target: [f32; 3],
        current: [f32; 3],
    },
    /// `not_at_target()`, once for a script that missed and reached nothing.
    NotAt { script: Uuid },
    /// `at_rot_target(integer handle, rotation targetrot, rotation ourrot)`.
    AtRot {
        script: Uuid,
        handle: i32,
        target: [f32; 4],
        current: [f32; 4],
    },
    /// `not_at_rot_target()`, once for a script that missed and reached
    /// nothing.
    NotAtRot { script: Uuid },
}

/// The squared distance `Vector3.DistanceSquared` (6401) compares, at the
/// library's own grouping: three differences squared and summed left to right,
/// the shape `Vector3.cs` 723-729 writes and `sound.rs` 160-167 already ports
/// over 21 recorded cases. A reordering can differ by an ulp.
pub fn distance_squared(a: [f32; 3], b: [f32; 3]) -> f32 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    let dz = a[2] - b[2];
    dx * dx + dy * dy + dz * dz
}

/// The quaternion dot `Quaternion.Dot` (6443) feeds to `Math.Acos`, summed
/// pairwise — `x*x + y*y` against `z*z + w*w` — in Ferroan's own order, not a
/// proved one: `Quaternion` is OpenMetaverse's, its body not in the pinned
/// source, so TB410 records that no recorded case may rest on a last bit. A dot
/// past one makes `acos` NaN, the pin clamps nothing (6443-6448), and an aligned
/// pair can answer `not_at_rot_target` ([Q466.md](../../../docs/found/Q466.md)).
pub fn quaternion_dot(a: [f32; 4], b: [f32; 4]) -> f32 {
    (a[0] * b[0] + a[1] * b[1]) + (a[2] * b[2] + a[3] * b[3])
}

/// The angle `CheckAtTargets` compares against the rotation tolerance
/// (6443-6448), at the reference's own shape: `2 * acos(dot)`, then the pin's
/// negative branch — dead code, `acos` answering in `[0, π]` so `2 * acos` is
/// never negative — and then the `2π` wrap for an angle past π. The comparison
/// against a NaN angle is false, so a NaN dot answers the `else` branch and the
/// script is told it is not at its target.
pub fn rotation_angle(target: [f32; 4], current: [f32; 4]) -> f64 {
    let dot = f64::from(quaternion_dot(target, current));
    let mut angle = 2.0 * dot.acos();
    if angle < 0.0 {
        angle = -angle;
    }
    if angle > std::f64::consts::PI {
        angle = 2.0 * std::f64::consts::PI - angle;
    }
    angle
}

/// One root's check: the pin's `SceneObjectGroup.CheckAtTargets` (6389-6479),
/// run for one group per frame from the region's walk.
///
/// The four listen flags are the pin's `m_scriptListens_atTarget`,
/// `m_scriptListens_notAtTarget`, `m_scriptListens_atRotTarget` and
/// `m_scriptListens_notAtRotTarget` (578-581), the object's aggregated
/// event-mask bits. A target with nobody listening costs nothing but is still
/// stored, and the whole kind is skipped when neither of its two bits is set
/// (6392, 6434).
///
/// The reply is the posts in the pin's order. The two `not_at` kinds come back
/// in first-missed order rather than the pin's `HashSet<UUID>` order, which is
/// unspecified; a recording carries at most one missing script per kind for
/// that reason, and [docs/found/Q466.md](../../../docs/found/Q466.md) records it.
pub fn check(
    registries: &TargetRegistries,
    pos: [f32; 3],
    rot: [f32; 4],
    pos_listen: bool,
    pos_not_listen: bool,
    rot_listen: bool,
    rot_not_listen: bool,
) -> Vec<TargetHit> {
    let mut hits: Vec<TargetHit> = Vec::new();

    // The position kind (6391-6431).
    if registries.pos_len() > 0 && (pos_listen || pos_not_listen) {
        let mut at: Vec<&PosTarget> = Vec::new();
        // The pin's `HashSet<UUID> notatTargets` (6395): a script enters it on
        // a miss and leaves it on a reach, so one `not_at_target` answers per
        // script per frame and a script that reached anything is silent.
        let mut notat: Vec<Uuid> = Vec::new();
        for target in registries.pos() {
            let owner = target.script.unwrap_or_else(Uuid::nil);
            if distance_squared(target.target, pos) <= target.tolerance_sq {
                if pos_listen {
                    at.push(target);
                }
                notat.retain(|held| *held != owner);
            } else if pos_not_listen && !notat.contains(&owner) {
                notat.push(owner);
            }
        }
        for target in at {
            hits.push(TargetHit::At {
                script: target.script.unwrap_or_else(Uuid::nil),
                handle: target.handle,
                target: target.target,
                current: pos,
            });
        }
        for owner in notat {
            hits.push(TargetHit::NotAt { script: owner });
        }
    }

    // The rotation kind (6433-6478).
    if registries.rot_len() > 0 && (rot_listen || rot_not_listen) {
        let mut at: Vec<&RotTarget> = Vec::new();
        let mut notat: Vec<Uuid> = Vec::new();
        for target in registries.rot() {
            let owner = target.script.unwrap_or_else(Uuid::nil);
            let angle = rotation_angle(target.target, rot);
            // `angle <= target.tolerance` (6448), the tolerance raw in radians.
            // C# widens the `float` tolerance to the `double` angle, so the
            // comparison is `double` against `double`, and a NaN on either side
            // answers false exactly as it does in the reference — which is why
            // this is the comparison itself and not the negation of a strict
            // greater-than, the two differing on a NaN.
            let reached = angle <= f64::from(target.tolerance);
            if reached {
                if rot_listen {
                    at.push(target);
                }
                notat.retain(|held| *held != owner);
            } else if rot_not_listen && !notat.contains(&owner) {
                notat.push(owner);
            }
        }
        for target in at {
            hits.push(TargetHit::AtRot {
                script: target.script.unwrap_or_else(Uuid::nil),
                handle: target.handle,
                target: target.target,
                current: rot,
            });
        }
        for owner in notat {
            hits.push(TargetHit::NotAtRot { script: owner });
        }
    }

    hits
}

#[cfg(test)]
mod tests {
    use super::*;

    fn script(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }

    fn pos(script: Uuid, at: [f32; 3], tolerance: f32, handle: i32) -> TargetRegistries {
        let mut registries = TargetRegistries::new();
        registries.register_pos(script, at, tolerance, handle);
        registries
    }

    #[test]
    fn the_position_tolerance_is_stored_squared_and_the_rotation_raw() {
        // `SceneObjectGroup.cs` 6322 stores `tolerance * tolerance` and 6270
        // stores the rotation's raw, so a negative position tolerance behaves as
        // its own square while a negative rotation tolerance can never be
        // satisfied: the angle is never negative (6444's branch is dead).
        let mut registries = TargetRegistries::new();
        registries.register_pos(script(1), [0.0, 0.0, 0.0], -2.0, 1);
        registries.register_rot(script(1), [0.0, 0.0, 0.0, 1.0], -2.0, 2);
        let at_origin = [0.0_f32, 0.0, 0.0];
        let identity = [0.0_f32, 0.0, 0.0, 1.0];
        // Two metres out: the position target's squared tolerance is 4 and the
        // squared distance is exactly 4, so it is reached on the inclusive
        // comparison; the rotation target's raw tolerance is -2 and its angle is
        // 0, which is not `<= -2`, so it misses and answers its own event.
        let hits = check(
            &registries,
            [2.0, 0.0, 0.0],
            identity,
            true,
            true,
            true,
            true,
        );
        assert_eq!(
            hits,
            vec![
                TargetHit::At {
                    script: script(1),
                    handle: 1,
                    target: [0.0, 0.0, 0.0],
                    current: [2.0, 0.0, 0.0],
                },
                TargetHit::NotAtRot { script: script(1) },
            ],
            "the negative position tolerance squared into a positive one and reached, while the \
             negative rotation tolerance of the same number never can"
        );

        // The same negative tolerance at zero distance: the rotation still
        // answers the miss, because an angle of 0 is not `<= -2`.
        let hits = check(&registries, at_origin, identity, true, true, true, true);
        assert_eq!(
            hits,
            vec![
                TargetHit::At {
                    script: script(1),
                    handle: 1,
                    target: [0.0, 0.0, 0.0],
                    current: at_origin,
                },
                TargetHit::NotAtRot { script: script(1) },
            ],
            "a negative rotation tolerance is never satisfied"
        );
    }

    #[test]
    fn a_nan_target_and_a_nan_tolerance_always_miss() {
        // No finite guard exists on either register or in the check
        // (`SceneObjectGroup.cs` 6401 and 6448), and every comparison against a
        // NaN is false, so the script is told it is not at its target on every
        // frame and never told it is.
        let nan = f32::NAN;
        let mut registries = TargetRegistries::new();
        registries.register_pos(script(1), [nan, 0.0, 0.0], 2.0, 1);
        registries.register_pos(script(1), [0.0, 0.0, 0.0], nan, 2);
        registries.register_rot(script(1), [nan, 0.0, 0.0, 1.0], 0.5, 3);
        let hits = check(
            &registries,
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
            true,
            true,
            true,
            true,
        );
        assert_eq!(
            hits,
            vec![
                TargetHit::NotAt { script: script(1) },
                TargetHit::NotAtRot { script: script(1) },
            ],
            "one not_at per script per frame, the pin's HashSet deduplicating"
        );
    }

    #[test]
    fn an_infinite_tolerance_always_reaches() {
        let mut registries = TargetRegistries::new();
        registries.register_pos(script(1), [0.0, 0.0, 0.0], f32::INFINITY, 1);
        registries.register_rot(script(1), [0.0, 0.0, 0.0, 1.0], f32::INFINITY, 2);
        let hits = check(
            &registries,
            [1.0e+30, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            true,
            true,
            true,
            true,
        );
        assert_eq!(
            hits,
            vec![
                TargetHit::At {
                    script: script(1),
                    handle: 1,
                    target: [0.0, 0.0, 0.0],
                    current: [1.0e+30, 0.0, 0.0],
                },
                TargetHit::AtRot {
                    script: script(1),
                    handle: 2,
                    target: [0.0, 0.0, 0.0, 1.0],
                    current: [0.0, 0.0, 1.0, 0.0],
                },
            ],
            "an infinite tolerance is reached at any pose"
        );
    }

    #[test]
    fn the_cap_is_eight_per_script_shared_between_the_two_kinds() {
        // `SceneObjectGroup.cs` 6279 and 6331: one list of eight per script,
        // both kinds drawing on it, the oldest evicted silently at the ninth.
        let mut registries = TargetRegistries::new();
        let owner = script(7);
        let mut evicted = Vec::new();
        for index in 0..8 {
            let registered = registries.register_pos(owner, [0.0, 0.0, 0.0], 1.0, index);
            assert!(
                !registered.evicted,
                "registration {index} hit the cap early"
            );
        }
        for index in 8..12 {
            let registered = registries.register_rot(owner, [0.0, 0.0, 0.0, 1.0], 1.0, index);
            assert!(
                registered.evicted,
                "registration {index} should have evicted"
            );
            evicted.push(registered.dropped);
        }
        assert_eq!(
            evicted,
            vec![Some(0), Some(1), Some(2), Some(3)],
            "the oldest goes first, the position handles the rotation kind evicts"
        );
        let (pos_handles, rot_handles) = registries.handles();
        assert_eq!(
            pos_handles,
            vec![4, 5, 6, 7],
            "the four position handles that stand"
        );
        assert_eq!(rot_handles, vec![8, 9, 10, 11], "the four rotation handles");
        assert_eq!(registries.pos_len(), 4);
        assert_eq!(registries.rot_len(), 4);
    }

    #[test]
    fn the_rotation_kind_evicts_from_its_own_registry_first() {
        // 6283-6285 tries `m_rotTargets` and falls back to `m_targets`; the
        // position kind at 6333-6336 does the other way round. A handle present
        // in both is impossible in the pin's own data, so the observable half is
        // which registry the dropped handle came out of.
        let mut registries = TargetRegistries::new();
        let owner = script(3);
        for index in 0..8 {
            registries.register_rot(owner, [0.0, 0.0, 0.0, 1.0], 1.0, index);
        }
        let registered = registries.register_rot(owner, [0.0, 0.0, 0.0, 1.0], 1.0, 8);
        assert_eq!(registered.dropped, Some(0));
        assert_eq!(
            registries.rot_len(),
            8,
            "the rotation registry still holds eight"
        );
        // The evicted handle is gone from the registry it was in.
        assert!(registries.rot().iter().all(|held| held.handle != 0));
    }

    #[test]
    fn a_freed_slot_is_reused_last_in_first_out() {
        // The pin's registries are .NET `Dictionary`s, whose freed slot the next
        // `Add` reuses — last freed first — and whose enumeration is slot order.
        // `CheckAtTargets` iterates `Values` and posts in that order (6399), so
        // a remove followed by a re-register changes the order the events fire
        // in, and a vec that shifts would answer differently.
        let mut registries = TargetRegistries::new();
        let owner = script(5);
        for handle in [10, 20, 30, 40] {
            registries.register_pos(owner, [0.0, 0.0, 0.0], 1.0, handle);
        }
        assert_eq!(registries.handles().0, vec![10, 20, 30, 40]);
        assert!(registries.unregister_pos(20));
        assert_eq!(
            registries.handles().0,
            vec![10, 30, 40],
            "the removed slot leaves a hole"
        );
        registries.register_pos(owner, [0.0, 0.0, 0.0], 1.0, 50);
        assert_eq!(
            registries.handles().0,
            vec![10, 50, 30, 40],
            "the new handle takes the freed slot, not the end"
        );
        // And the check posts in that order.
        let hits = check(
            &registries,
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
            true,
            false,
            false,
            false,
        );
        let handles: Vec<i32> = hits
            .iter()
            .map(|hit| match *hit {
                TargetHit::At { handle, .. } => handle,
                _ => -1,
            })
            .collect();
        assert_eq!(
            handles,
            vec![10, 50, 30, 40],
            "the posts follow the enumeration order"
        );
    }

    #[test]
    fn one_not_at_answers_per_script_and_a_reach_cancels_it() {
        // 6395-6411: the pin's `HashSet<UUID>` is local to one frame, so a
        // script with three failing targets gets one `not_at_target`, and any
        // target it reached removes it from the set (6405).
        let mut registries = TargetRegistries::new();
        let owner = script(9);
        registries.register_pos(owner, [10.0, 0.0, 0.0], 1.0, 1);
        registries.register_pos(owner, [20.0, 0.0, 0.0], 1.0, 2);
        registries.register_pos(owner, [30.0, 0.0, 0.0], 1.0, 3);
        let hits = check(
            &registries,
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
            true,
            true,
            false,
            false,
        );
        assert_eq!(
            hits,
            vec![TargetHit::NotAt { script: owner }],
            "one not_at_target for three misses of one script"
        );

        // Now put one inside. The pin's cancellation is `notatTargets.Remove`
        // at 6405, run inside the same loop that adds, so it cancels only a
        // miss the loop has already recorded: a reach visited **before** the
        // misses leaves the script in the set and its `not_at_target` fires
        // anyway. That is order-dependent, and the order is the registry's
        // enumeration order, so this is the case that proves the slot model.
        registries.unregister_pos(1);
        registries.register_pos(owner, [0.0, 0.0, 0.0], 1.0, 4);
        let hits = check(
            &registries,
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
            true,
            true,
            false,
            false,
        );
        assert_eq!(
            hits,
            vec![
                TargetHit::At {
                    script: owner,
                    handle: 4,
                    target: [0.0, 0.0, 0.0],
                    current: [0.0, 0.0, 0.0],
                },
                TargetHit::NotAt { script: owner },
            ],
            "the freed slot is reused, so the reach is visited first and cannot cancel a miss \
             that has not been recorded yet"
        );
    }

    #[test]
    fn a_reach_visited_last_cancels_the_miss_before_it() {
        // The other half of the same rule: with the reach enumerated last, the
        // misses are already in the pin's set when 6405 runs, and the script's
        // `not_at_target` is cancelled. An implementation that kept a plain
        // vec — where the re-registered handle would land at the end and the
        // reach would still come first — answers the frame above and this one
        // differently, and only one of them is the pin's.
        let mut registries = TargetRegistries::new();
        let owner = script(13);
        registries.register_pos(owner, [20.0, 0.0, 0.0], 1.0, 1);
        registries.register_pos(owner, [30.0, 0.0, 0.0], 1.0, 2);
        registries.register_pos(owner, [0.0, 0.0, 0.0], 1.0, 3);
        let hits = check(
            &registries,
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
            true,
            true,
            false,
            false,
        );
        assert_eq!(
            hits,
            vec![TargetHit::At {
                script: owner,
                handle: 3,
                target: [0.0, 0.0, 0.0],
                current: [0.0, 0.0, 0.0],
            }],
            "the reach is visited last and cancels the two misses before it"
        );
    }

    #[test]
    fn the_at_target_has_no_deduplication_and_fires_every_frame() {
        // There is no fired flag on either record (161-175) and no
        // bookkeeping in the check, so a script sitting inside its tolerance is
        // told on every frame — which is what fills the engine's 64-deep event
        // queue in under six seconds at the pin's ~11 frames per second.
        let registries = pos(script(1), [0.0, 0.0, 0.0], 2.0, 1);
        for frame in 0..3 {
            let hits = check(
                &registries,
                [0.0, 0.0, 0.0],
                [0.0, 0.0, 0.0, 1.0],
                true,
                true,
                false,
                false,
            );
            assert_eq!(hits.len(), 1, "frame {frame} raised nothing");
        }
    }

    #[test]
    fn the_posts_come_in_the_pins_own_order() {
        // 6415-6430 then 6462-6477: every reached position target, then the
        // position misses, then the rotation reaches, then the rotation misses.
        let mut registries = TargetRegistries::new();
        let owner = script(11);
        registries.register_pos(owner, [0.0, 0.0, 0.0], 1.0, 1);
        registries.register_pos(owner, [50.0, 0.0, 0.0], 1.0, 2);
        registries.register_rot(owner, [0.0, 0.0, 0.0, 1.0], 0.1, 3);
        registries.register_rot(owner, [0.0, 0.0, 1.0, 0.0], 0.1, 4);
        let hits = check(
            &registries,
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
            true,
            true,
            true,
            true,
        );
        assert_eq!(
            hits.iter().map(std::mem::discriminant).collect::<Vec<_>>(),
            vec![
                std::mem::discriminant(&TargetHit::At {
                    script: owner,
                    handle: 0,
                    target: [0.0; 3],
                    current: [0.0; 3],
                }),
                std::mem::discriminant(&TargetHit::NotAt { script: owner }),
                std::mem::discriminant(&TargetHit::AtRot {
                    script: owner,
                    handle: 0,
                    target: [0.0; 4],
                    current: [0.0; 4],
                }),
                std::mem::discriminant(&TargetHit::NotAtRot { script: owner }),
            ],
            "every position post, then every rotation post, in the pin's own order"
        );
    }

    #[test]
    fn the_angle_wraps_past_pi_and_the_negative_branch_is_dead() {
        // 6443-6448: `2 * acos(dot)`, the negative branch, then `2π - angle`
        // for an angle past π.
        let identity = [0.0_f32, 0.0, 0.0, 1.0];
        // A quarter turn about z: the dot with the identity is cos(π/4), so the
        // angle is 2 · π/4 = π/2.
        let root_half = std::f64::consts::FRAC_1_SQRT_2 as f32;
        let angle = rotation_angle([root_half, 0.0, 0.0, root_half], identity);
        assert!(
            (angle - std::f64::consts::PI / 2.0).abs() < 1e-6,
            "a quarter turn answers π/2, got {angle}"
        );
        // A half turn about z: the dot is 0, the angle is 2 · π/2 = π, and π is
        // not past π, so the wrap does not run.
        let half = rotation_angle([0.0, 0.0, 1.0, 0.0], identity);
        assert!(
            (half - std::f64::consts::PI).abs() < 1e-6,
            "a half turn answers π exactly, got {half}"
        );
        // The wrap: a unit target whose w is -0.98 has a dot of -0.98 with the
        // identity, so `2 · acos(-0.98)` is about 5.885 rad, past π, and the
        // wrap brings it to 2π - 5.885 ≈ 0.398. Without the wrap this target —
        // which is a small turn the other way — would answer a miss at every
        // tolerance a script would write.
        let wrap_target = [0.199_f32, 0.0, 0.0, -0.98];
        let wrapped = rotation_angle(wrap_target, identity);
        // The dot is computed in `f32` and widened, so the expected uses the
        // same `f32` value of -0.98 and not the exact decimal.
        let dot = f64::from(-0.98_f32);
        assert!(
            (wrapped - (2.0 * std::f64::consts::PI - 2.0 * dot.acos())).abs() < 1e-12,
            "the wrap, got {wrapped}"
        );
        assert!(
            wrapped > 0.39 && wrapped < 0.41,
            "the wrapped angle is about 0.398, got {wrapped}"
        );
        // Antipodal quaternions name the same rotation: the dot is -1, the angle
        // is 2π and the wrap answers 0.
        let antipodal = rotation_angle([0.0, 0.0, 0.0, -1.0], identity);
        assert!(
            antipodal.abs() < 1e-6,
            "an antipodal pair answers 0, got {antipodal}"
        );
        // `angle < 0` at 6444 can never fire, `acos` answering in [0, π], and
        // the port keeps the branch because dropping it would answer differently
        // on a NaN dot than the reference does not.
        assert!(rotation_angle([1.0, 0.0, 0.0, 0.0], identity) >= 0.0);
    }

    #[test]
    fn a_dot_product_past_one_makes_the_angle_nan_and_the_pin_clamps_nothing() {
        // 6443 feeds `Quaternion.Dot` straight to `Math.Acos` with no clamp to
        // [-1, 1]. A unit quaternion's dot is 1 mathematically and 1.0000001 by
        // float error, and `acos` of that is NaN, so an exactly aligned pair can
        // answer `not_at_rot_target`. Recorded as a divergence in
        // docs/found/Q466.md rather than fixed, because fixing it would answer
        // differently from the pin.
        let over = [0.0_f32, 0.0, 0.0, 1.0 + f32::EPSILON];
        let identity = [0.0_f32, 0.0, 0.0, 1.0];
        let angle = rotation_angle(over, identity);
        assert!(
            angle.is_nan(),
            "an unclamped dot past one answers NaN, got {angle}"
        );
        let mut registries = TargetRegistries::new();
        registries.register_rot(script(1), over, 0.5, 1);
        let hits = check(&registries, [0.0; 3], identity, false, false, true, true);
        assert_eq!(hits, vec![TargetHit::NotAtRot { script: script(1) }]);
    }

    #[test]
    fn removing_one_script_leaves_another_on_the_same_root() {
        // `RemoveScriptTargets` (6369-6387) takes the handles of the one script
        // the script id names.
        let mut registries = TargetRegistries::new();
        let first = script(21);
        let second = script(22);
        registries.register_pos(first, [0.0, 0.0, 0.0], 1.0, 1);
        registries.register_rot(second, [0.0, 0.0, 0.0, 1.0], 1.0, 2);
        registries.register_pos(first, [1.0, 0.0, 0.0], 1.0, 3);
        registries.remove_script(first);
        assert!(!registries.is_empty(), "the second script's target stands");
        let (pos_handles, rot_handles) = registries.handles();
        assert!(
            pos_handles.is_empty(),
            "the first script's position handles went"
        );
        assert_eq!(rot_handles, vec![2]);
    }

    #[test]
    fn the_event_mask_clear_empties_a_whole_kind_and_leaves_the_handle_lists() {
        // 3094-3101 and 3108-3115: when the object's scripts between them
        // advertise neither of a kind's two events, that kind's registry is
        // emptied for every script, and `m_targetsByScript` is left standing.
        // The stale lists are the pin's own accounting hole: a registration
        // after the clear counts handles that are in no registry, so its cap
        // evicts dead numbers and a live target can go out of order.
        let mut registries = TargetRegistries::new();
        let first = script(31);
        let second = script(32);
        for index in 0..8 {
            registries.register_pos(first, [0.0, 0.0, 0.0], 1.0, index);
        }
        registries.register_pos(second, [0.0, 0.0, 0.0], 1.0, 100);
        registries.clear_kind(false);
        assert_eq!(registries.pos_len(), 0, "the whole position registry went");
        assert_eq!(registries.rot_len(), 0);
        // The handle lists stand, so the cap still counts them: the ninth
        // registration of the first script evicts a handle that is in no
        // registry, and the registration it was meant to protect survives.
        let registered = registries.register_pos(first, [0.0, 0.0, 0.0], 1.0, 200);
        assert!(registered.evicted);
        assert_eq!(
            registered.dropped,
            Some(0),
            "the stale list's oldest, in no registry"
        );
        assert_eq!(
            registries.pos_len(),
            1,
            "only the new registration is stored"
        );
        // And the clear is not symmetric across the two locks: the position
        // clear leaves the rotation registry alone (3094 locks `m_targets`,
        // 3108 locks `m_rotTargets`).
        registries.register_rot(second, [0.0, 0.0, 0.0, 1.0], 1.0, 300);
        registries.clear_kind(false);
        assert_eq!(
            registries.rot_len(),
            1,
            "the rotation registry survived a position clear"
        );
    }

    #[test]
    fn an_unknown_handle_removes_nothing() {
        // 6353 and 6301: the `TryGetValue` fails and nothing is removed, and
        // neither registry is consulted beyond the emptiness test — so a
        // rotation handle passed to `llTargetRemove` is a no-op too.
        let mut registries = pos(script(1), [0.0, 0.0, 0.0], 1.0, 1);
        registries.register_rot(script(1), [0.0, 0.0, 0.0, 1.0], 1.0, 2);
        assert!(
            !registries.unregister_pos(999),
            "an unknown handle removes nothing"
        );
        assert!(
            !registries.unregister_pos(2),
            "a rotation handle is not a position handle"
        );
        assert!(!registries.is_empty());
        assert!(
            !registries.unregister_rot(1),
            "a position handle is not a rotation handle"
        );
        assert!(registries.unregister_rot(2));
        assert!(!registries.is_empty(), "the position target stands");
    }

    #[test]
    fn the_last_removal_empties_the_root_and_the_walk_drops_it() {
        let mut registries = pos(script(1), [0.0, 0.0, 0.0], 1.0, 1);
        assert!(!registries.is_empty());
        assert!(registries.unregister_pos(1));
        assert!(
            registries.is_empty(),
            "6364's test is what takes the group out of the walk"
        );
    }

    #[test]
    fn a_kind_with_nobody_listening_is_skipped_but_still_stored() {
        // 6392 and 6434: the gate is `Count > 0 && (at || not_at)`, so a target
        // with nobody listening costs nothing but is still stored, and the
        // removal of it still answers.
        let registries = pos(script(1), [0.0, 0.0, 0.0], 1.0, 1);
        let hits = check(
            &registries,
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
            false,
            false,
            true,
            true,
        );
        assert!(
            hits.is_empty(),
            "neither position bit is set, so the position kind is skipped"
        );
        assert_eq!(registries.pos_len(), 1, "and the target is still stored");
    }

    /// `fixtures/sound/geometry.json`, the capture the sound oracle writes from
    /// the pin. See `fixtures/sound/README.md`. This file reads it beside
    /// `sound.rs` rather than sharing a helper, because the two hold separate
    /// ports of the same shape and each is owed its own check against the
    /// reference's bits.
    fn recorded_geometry() -> serde_json::Value {
        let text = include_str!("../../../fixtures/sound/geometry.json");
        serde_json::from_str(text).expect("sound geometry fixture")
    }

    fn geometry_vector(value: &serde_json::Value) -> [f32; 3] {
        let mut out = [0.0f32; 3];
        for (slot, item) in out.iter_mut().zip(value.as_array().expect("vector")) {
            *slot = item.as_f64().expect("number") as f32;
        }
        out
    }

    /// The fixture records the answer's IEEE-754 single precision pattern as
    /// hex. Comparing the pattern and not a decimal is what catches a port that
    /// narrowed once too many or squared in `double`.
    fn geometry_bits(value: &serde_json::Value) -> u32 {
        u32::from_str_radix(value.as_str().expect("hex bits"), 16).expect("hex bits")
    }

    /// Every recorded case must be read, so a fixture that lost a section cannot
    /// pass by iterating over nothing.
    fn geometry_cases(document: &serde_json::Value, section: &str) -> Vec<serde_json::Value> {
        let found = document["geometry"][section]
            .as_array()
            .unwrap_or_else(|| panic!("the fixture has no {section} section"));
        assert!(
            !found.is_empty(),
            "the fixture's {section} section is empty"
        );
        found.clone()
    }

    /// 6401's `Vector3.DistanceSquared`, held to the pin's own recorded bits
    /// rather than to an expression of this file: the capture `sound.rs`
    /// 506-521 asserts, read here against this file's copy of the shape.
    ///
    /// The grouping the name claims is what the capture is for. Two of its 21
    /// cases move under a reordering: `float-difference`, recorded `485269e8`
    /// and answered `485269e9` by a right-then-left sum, and
    /// `double-rounded-square`, recorded `45e235c4` and answered `45e235c3`.
    /// Both patterns are in the fixture, so a reader can check the claim
    /// against it. The left-to-right f32 sum reproduces all 21 recorded bits,
    /// which is what fixes the reference's order as the one `Vector3.cs`
    /// 723-729 writes.
    #[test]
    fn the_squared_distance_is_summed_left_to_right() {
        let document = recorded_geometry();
        let mut seen = 0;
        for case in geometry_cases(&document, "distance_squared") {
            let a = geometry_vector(&case["a"]);
            let b = geometry_vector(&case["b"]);
            assert_eq!(
                distance_squared(a, b).to_bits(),
                geometry_bits(&case["bits"]),
                "{}: DistanceSquared({a:?}, {b:?})",
                case["name"].as_str().unwrap_or("?")
            );
            seen += 1;
        }
        assert_eq!(seen, 21, "every recorded case was read");
    }

    /// The dot, at the scope TB410 leaves it. `Quaternion.Dot`'s body is not in
    /// the pinned source, so no recorded case may rest on its last bit and no
    /// grouping is claimed for it here. What these assert is the formula and not
    /// the order: a unit quaternion against itself is exactly one, two
    /// orthogonal unit quaternions are exactly zero, and the third pins which
    /// slot each factor lands in. Every product is dyadic, so all three hold in
    /// any precision, and a dropped term, a wrong sign or a swapped axis moves
    /// one of them.
    #[test]
    fn the_dot_is_the_sum_of_four_products_and_claims_no_order() {
        let unit = [0.5_f32, 0.5, 0.5, 0.5];
        assert_eq!(quaternion_dot(unit, unit), 1.0, "a unit against itself");
        let turned = [0.5_f32, -0.5, -0.5, 0.5];
        assert_eq!(quaternion_dot(unit, turned), 0.0, "orthogonal unit pairs");
        assert_eq!(
            quaternion_dot([1.0, 0.0, 0.0, 0.0], turned),
            0.5,
            "the first slot is the one that carries"
        );
    }

    #[test]
    fn the_boundary_is_inclusive_on_both_kinds() {
        // `<=` at 6401 and 6448: a target exactly at the tolerance is reached.
        let mut registries = TargetRegistries::new();
        // A tolerance of 2 stores its own square, 4, so a squared distance of
        // exactly 4 at [2, 0, 0] is on the boundary.
        registries.register_pos(script(1), [0.0, 0.0, 0.0], 2.0, 1);
        registries.register_rot(script(1), [0.0, 0.0, 0.0, 1.0], 1.0, 2);
        let hits = check(
            &registries,
            [2.0, 0.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
            true,
            true,
            true,
            true,
        );
        assert_eq!(
            hits.iter()
                .map(|hit| match *hit {
                    TargetHit::At { handle, .. } | TargetHit::AtRot { handle, .. } => handle,
                    _ => -1,
                })
                .collect::<Vec<i32>>(),
            vec![1, 2],
            "a squared distance of exactly 4 and an angle of exactly 0 both reach"
        );
        // One ulp past and both miss.
        let hits = check(
            &registries,
            [2.0_f32.next_up(), 0.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
            true,
            true,
            false,
            false,
        );
        assert_eq!(hits, vec![TargetHit::NotAt { script: script(1) }]);
    }
}
