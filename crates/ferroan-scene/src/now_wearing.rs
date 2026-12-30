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
//   Source/OpenSim.Region.CoreModules/Avatar/AvatarFactory/AvatarFactoryModule.cs
//     (Client_OnAvatarNowWearing 1311, MergeNowWearing 1370, SameItemIds 1412)
//     at Pin10 7dbaf74dd6d4c520d31875b7e37a31fade29323a
//   Source/OpenSim.Framework/AvatarWearingArgs.cs (the nested Wearable)
//   Source/OpenSim.Framework/AvatarWearable.cs (Add 151, GetAsset 221 — the two
//     members MergeNowWearing calls; the Rust layers live in
//     crates/ferroan-services/src/avatar/appearance.rs and already carry Add)
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//     (HandlerAgentIsNowWearing 9364 — the packet the rows arrive in)
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! `AgentIsNowWearing`: fold the outfit a viewer says it is wearing into the
//! outfit the presence already holds, and report whether anything moved.
//!
//! `AvatarFactoryModule.Client_OnAvatarNowWearing` (1311) resolves the
//! presence, calls [`merge_now_wearing`], and returns without queueing when
//! nothing changed. Under the appearance lock it stores the merged set on the
//! presence and calls `QueueAppearanceSave`, whose 5 s deadline the frame's
//! own timer fires. It sends nothing: the module's comment at 1345-1346 is
//! that the iswearing triggers a fresh set of visual-parameter and baked
//! texture changes and the appearance goes out when those complete through
//! `AgentSetAppearance`.
//!
//! The merge is the part the pin rewrote. Before it, a partial
//! `AgentIsNowWearing` — an incomplete inventory fetch, a bot, a gateway —
//! built a fresh appearance holding only the slots the viewer named and
//! deleted every wearable it did not list, and the loss was persisted and so
//! self-reinforcing. `MergeNowWearing` (1370) is the pure function that fixed
//! it: unlisted slots keep their contents, a listed slot is replaced by
//! exactly the listed items, and an item id of zero contributes nothing, so
//! "type X, item zero" still means "clear slot X". Asset ids carry over from
//! the existing set for items already known; a new item gets zero and the
//! save resolves it from the inventory
//! (`SetAppearanceAssets`, 940, in `ferroan-region`'s save worker).
//!
//! [`same_item_ids`] compares item ids only, never assets, which is why an
//! asset-only change reports no change and is not saved.

use ferroan_services::avatar::{AppearanceItem, WearableLayers};
use uuid::Uuid;

/// One `AgentIsNowWearing` row, as `HandlerAgentIsNowWearing` (9364) reads it:
/// the `WearableData` block's `ItemID` and `WearableType`. The handler builds
/// one `AvatarWearingArgs.Wearable` per row and appends it in packet order, so
/// the order the rows arrive in is the order they are folded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wearing {
    /// `WearableData.ItemID`. Zero means "not wearing this type", the sense
    /// `AvatarWearable.Add` (153) gives it.
    pub item: Uuid,
    /// `WearableData.WearableType`, an `AvatarWearable` slot index. The
    /// template types it `U8`, so a slot is at most 255 and the slots a list can
    /// name are bounded by the template rather than by the packet's row count.
    /// The merged set can be wider than that when the stored set is: the avatar
    /// service's reader grows it to the packed array's length within
    /// `avatar.rows` (4,096), and every slot past 255 is one a packet cannot
    /// name and the fold keeps (Q917 FIX 5).
    pub slot: u8,
}

/// Every slot a viewer can name. `AgentIsNowWearingPacket`'s
/// `WearableDataBlock.WearableType` is a byte in the template, so the pin's
/// `HashSet<int>` is dense here and the slots a list can name are bounded by the
/// template rather than by the packet's row count. A stored set wider than this
/// table is not a second bound of the same kind: the rows past it are unlisted
/// by definition and [`merge_now_wearing`] copies them, so the table's width
/// says nothing about the merged set's.
///
/// Public because a circuit holding two refused posts has to answer the same
/// question over the same space — which slots can a held list name — and the
/// answer is this table's width, not a second constant (`Q917`).
pub const SLOTS: usize = u8::MAX as usize + 1;

/// `AvatarFactoryModule.MergeNowWearing` (1370-1410).
///
/// Returns the merged set and whether it differs from `existing` in any item
/// id. Neither argument is mutated. A slot the viewer listed is replaced by
/// exactly the listed items; a slot it did not name keeps its current items;
/// a listed item of zero contributes nothing, so a type listed only with zero
/// ends up empty. The merged set is as long as the widest of the existing set
/// and the highest listed slot plus one, so it can grow.
pub fn merge_now_wearing(
    existing: &[WearableLayers],
    now: &[Wearing],
) -> (Vec<WearableLayers>, bool) {
    let mut length = existing.len();
    // `HashSet<int>` of the listed types, as a dense table because the slot is
    // a `u8`: 256 bytes on the stack, and no allocation to bound.
    let mut listed = [false; SLOTS];
    for wear in now {
        listed[usize::from(wear.slot)] = true;
        length = length.max(usize::from(wear.slot) + 1);
    }

    let mut merged = vec![WearableLayers::default(); length];
    for (index, layer) in merged.iter_mut().enumerate() {
        // A slot the viewer listed. The table is dense over the slot space the
        // packet's byte can reach, and a stored row can be wider than that: the
        // avatar service's own reader grows the wearables to the packed array's
        // length, which `avatar.rows` bounds at 4,096
        // (`docs/limits/avatar.rows.md`). Every slot past the packet's reach is
        // unlisted by definition — `MergeNowWearing` 1391-1396 keeps what the
        // agent already has — so the index is tested against the table's end
        // rather than assuming the two widths meet (Q917 FIX 5).
        if index < SLOTS && listed[index] {
            continue;
        }
        // Unlisted slot: keep what the agent already has.
        if let Some(current) = existing.get(index) {
            for item in current.items() {
                layer.add(*item);
            }
        }
    }

    for wear in now {
        // Listed slot: exactly the listed items. `add` ignores a zero item, so
        // a zero entry clears, and the asset carries over from the existing set
        // for an item already known in that slot and is zero for a new one.
        let asset = existing
            .get(usize::from(wear.slot))
            .map_or_else(Uuid::nil, |layer| layer.get_asset(wear.item));
        merged[usize::from(wear.slot)].add(AppearanceItem {
            item: wear.item,
            asset,
        });
    }

    let changed = !same_item_ids(existing, &merged);
    (merged, changed)
}

/// `AvatarFactoryModule.SameItemIds` (1412-1428), read off `merge_now_wearing`'s
/// own result: `changed` is its negation.
///
/// Per slot the two sets must hold the same count and the same item ids in the
/// same order. Asset ids do not take part, so an appearance whose only change
/// is a resolved asset reports no change and `Client_OnAvatarNowWearing`
/// (1332) queues no save.
pub fn same_item_ids(existing: &[WearableLayers], merged: &[WearableLayers]) -> bool {
    for index in 0..existing.len().max(merged.len()) {
        let before = existing.get(index).map_or(&[][..], |layer| layer.items());
        let after = merged.get(index).map_or(&[][..], |layer| layer.items());
        if before.len() != after.len() {
            return false;
        }
        for (left, right) in before.iter().zip(after) {
            if left.item != right.item {
                return false;
            }
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(seed: u128) -> Uuid {
        Uuid::from_u128(seed)
    }

    fn layer(items: &[(u128, u128)]) -> WearableLayers {
        let mut out = WearableLayers::default();
        for (item_id, asset_id) in items {
            out.add(AppearanceItem {
                item: item(*item_id),
                asset: item(*asset_id),
            });
        }
        out
    }

    /// A viewer lists its shirt as a new item and keeps everything else. Only
    /// slot 4 changes, and the new item carries a zero asset until the save
    /// resolves it.
    #[test]
    fn a_listed_slot_is_replaced_and_an_unlisted_one_keeps_its_items() {
        let existing = vec![
            layer(&[(1, 11)]),
            WearableLayers::default(),
            layer(&[(3, 33)]),
        ];
        let now = [Wearing {
            item: item(4),
            slot: 4,
        }];
        let (merged, changed) = merge_now_wearing(&existing, &now);
        assert!(changed);
        assert_eq!(merged.len(), 5);
        assert_eq!(
            merged[0].items(),
            &[AppearanceItem {
                item: item(1),
                asset: item(11)
            }]
        );
        assert!(merged[1].items().is_empty());
        assert_eq!(
            merged[2].items(),
            &[AppearanceItem {
                item: item(3),
                asset: item(33)
            }]
        );
        assert_eq!(
            merged[4].items(),
            &[AppearanceItem {
                item: item(4),
                asset: Uuid::nil()
            }]
        );
    }

    /// The defect the merge exists to prevent: a partial list that names one
    /// slot must not delete the others.
    #[test]
    fn a_partial_list_deletes_nothing_it_does_not_name() {
        let existing = vec![
            layer(&[(1, 11)]),
            layer(&[(2, 22)]),
            layer(&[(3, 33)]),
            layer(&[(4, 44)]),
            layer(&[(5, 55)]),
        ];
        let now = [Wearing {
            item: item(9),
            slot: 2,
        }];
        let (merged, changed) = merge_now_wearing(&existing, &now);
        assert!(changed);
        assert_eq!(merged.len(), existing.len());
        for slot in [0usize, 1, 3, 4] {
            assert_eq!(merged[slot].items(), existing[slot].items(), "slot {slot}");
        }
    }

    /// An item already in the slot keeps its asset; an item the slot does not
    /// know gets zero for the save to resolve.
    #[test]
    fn an_asset_carries_over_for_a_known_item_and_is_zero_for_a_new_one() {
        let existing = vec![layer(&[(7, 77)])];
        let now = [
            Wearing {
                item: item(7),
                slot: 0,
            },
            Wearing {
                item: item(8),
                slot: 0,
            },
        ];
        let (merged, changed) = merge_now_wearing(&existing, &now);
        assert!(changed);
        assert_eq!(
            merged[0].items(),
            &[
                AppearanceItem {
                    item: item(7),
                    asset: item(77)
                },
                AppearanceItem {
                    item: item(8),
                    asset: Uuid::nil()
                },
            ]
        );
    }

    /// "Type X, item zero" clears slot X, the historical meaning of zero.
    #[test]
    fn a_zero_item_clears_its_slot() {
        let existing = vec![layer(&[(1, 11)])];
        let now = [Wearing {
            item: Uuid::nil(),
            slot: 0,
        }];
        let (merged, changed) = merge_now_wearing(&existing, &now);
        assert!(changed);
        assert!(merged[0].items().is_empty());
    }

    /// A list that names the same items in the same slots changes nothing, so
    /// no save is queued.
    #[test]
    fn a_list_that_matches_the_stored_set_reports_no_change() {
        let existing = vec![layer(&[(1, 11)]), layer(&[(2, 22)])];
        let now = [
            Wearing {
                item: item(1),
                slot: 0,
            },
            Wearing {
                item: item(2),
                slot: 1,
            },
        ];
        let (_, changed) = merge_now_wearing(&existing, &now);
        assert!(!changed);
    }

    /// `SameItemIds` reads item ids and counts only, so an appearance whose
    /// only difference is an asset is not a change and is not saved.
    #[test]
    fn an_asset_only_difference_is_not_a_change() {
        let before = layer(&[(1, 11)]);
        let after = layer(&[(1, 99)]);
        assert!(same_item_ids(std::slice::from_ref(&before), &[after]));
        assert!(same_item_ids(&[], &[WearableLayers::default()]));
        assert!(!same_item_ids(&[before], &[WearableLayers::default()]));
    }

    /// Two changes inside one save window both survive: the second list folds
    /// into the set the first produced, not into the stored one.
    #[test]
    fn two_lists_in_one_window_both_survive() {
        let stored = vec![layer(&[(1, 11)])];
        let first = merge_now_wearing(
            &stored,
            &[Wearing {
                item: item(2),
                slot: 1,
            }],
        );
        let (merged, changed) = merge_now_wearing(
            &first.0,
            &[Wearing {
                item: item(3),
                slot: 2,
            }],
        );
        assert!(changed);
        assert_eq!(merged.len(), 3);
        assert_eq!(merged[0].items(), stored[0].items());
        assert_eq!(merged[1].items()[0].item, item(2));
        assert_eq!(merged[2].items()[0].item, item(3));
    }

    /// A slot beyond the stored set grows the merged set, and every slot
    /// between it and the old length is empty rather than missing.
    #[test]
    fn a_slot_beyond_the_stored_set_grows_it() {
        let existing = vec![layer(&[(1, 11)])];
        let now = [Wearing {
            item: item(16),
            slot: 16,
        }];
        let (merged, changed) = merge_now_wearing(&existing, &now);
        assert!(changed);
        assert_eq!(merged.len(), 17);
        assert!(merged[1..16].iter().all(|layer| layer.items().is_empty()));
        assert_eq!(merged[16].items()[0].item, item(16));
    }

    /// Q917 FIX 5. The stored-row reader grows the wearables to the packed
    /// array's length and bounds that width by `avatar.rows` at 4,096
    /// (`docs/limits/avatar.rows.md`, `ferroan-services`' `to_appearance`), so a
    /// stored set can be far wider than the 256 slots the packet's `WearableType`
    /// byte can name. The dense `listed` table covers the packet's reach only,
    /// and every stored slot past it is unlisted by definition: it keeps what the
    /// agent already has (`MergeNowWearing` 1391-1396) instead of indexing past
    /// the table's end.
    #[test]
    fn a_stored_set_wider_than_the_slot_table_keeps_every_unlisted_slot() {
        const WIDTH: usize = 4_096;
        let existing: Vec<WearableLayers> = (0..WIDTH)
            .map(|slot| {
                let mut layer = WearableLayers::default();
                if slot != 5 {
                    layer.add(AppearanceItem {
                        item: item(slot as u128 + 1),
                        asset: item(slot as u128 + 2),
                    });
                }
                layer
            })
            .collect();
        let now = [Wearing {
            item: item(9_000),
            slot: 5,
        }];
        let (merged, changed) = merge_now_wearing(&existing, &now);
        assert!(changed);
        assert_eq!(merged.len(), WIDTH);
        assert_eq!(
            merged[5].items(),
            &[AppearanceItem {
                item: item(9_000),
                asset: Uuid::nil()
            }]
        );
        for slot in [0usize, 4, 255, 256, 300, WIDTH - 1] {
            assert_eq!(
                merged[slot].items(),
                existing[slot].items(),
                "slot {slot} kept what the agent already had"
            );
        }
    }

    /// An empty existing set and an empty list merge to nothing, and the pin's
    /// null argument reads as an empty set.
    #[test]
    fn an_empty_set_and_an_empty_list_merge_to_nothing() {
        let (merged, changed) = merge_now_wearing(&[], &[]);
        assert!(merged.is_empty());
        assert!(!changed);
    }

    /// `fixtures/viewer-bakes/cases.json`, the recording `tools/viewer-bakes-oracle`
    /// writes against the pinned reference, and the assertion that it was taken
    /// against the pin this module's header names.
    fn viewer_bakes_fixture() -> serde_json::Value {
        let text = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/viewer-bakes/cases.json"
        ))
        .unwrap();
        let fixture: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(
            fixture["revision"].as_str().unwrap(),
            ferroan_diag::TRANQUILLITY_PIN,
            "the recording was taken against another revision of the reference"
        );
        fixture
    }

    fn id(text: &str) -> Uuid {
        Uuid::parse_str(text).unwrap()
    }

    /// The set the pin folded into, rebuilt from the rows it recorded and the
    /// width it recorded. The two are separate because the rows are the
    /// *non-empty* slots only: a set of fifteen with six items in it records six
    /// rows, and `a-null-set` records none at all, so the width cannot be read
    /// back off the rows. `AvatarAppearance.Wearables` is a plain array
    /// (`AvatarAppearance.cs` 160) whose length is the width the fold sees, and
    /// the recording keeps it (`AvatarWearable.MAX_WEARABLES`, the legacy
    /// fifteen, one, or none) beside them. A layer holds no index of its own, so
    /// an item's index is its position in the slot, which is the order the rows
    /// arrive in.
    fn layers_from(rows: &serde_json::Value, width: usize) -> Vec<WearableLayers> {
        let mut per_slot: Vec<Vec<AppearanceItem>> = vec![Vec::new(); width];
        for row in rows.as_array().unwrap() {
            let slot = row["type"].as_u64().unwrap() as usize;
            assert!(
                slot < width,
                "a recorded row names slot {slot} of a set {} wide",
                width
            );
            per_slot[slot].push(AppearanceItem {
                item: id(row["item"].as_str().unwrap()),
                asset: id(row["asset"].as_str().unwrap()),
            });
        }
        per_slot
            .into_iter()
            .map(|items| {
                let mut layer = WearableLayers::default();
                for item in items {
                    layer.add(item);
                }
                layer
            })
            .collect()
    }

    /// Every non-empty row of a set as `(slot, index, item, asset)`, the shape the
    /// oracle records.
    fn rows_of(layers: &[WearableLayers]) -> Vec<(usize, usize, Uuid, Uuid)> {
        layers
            .iter()
            .enumerate()
            .flat_map(|(slot, layer)| {
                layer
                    .items()
                    .iter()
                    .enumerate()
                    .map(move |(index, item)| (slot, index, item.item, item.asset))
            })
            .collect()
    }

    fn recorded_rows(rows: &serde_json::Value) -> Vec<(usize, usize, Uuid, Uuid)> {
        rows.as_array()
            .unwrap()
            .iter()
            .map(|row| {
                (
                    row["type"].as_u64().unwrap() as usize,
                    row["index"].as_u64().unwrap() as usize,
                    id(row["item"].as_str().unwrap()),
                    id(row["asset"].as_str().unwrap()),
                )
            })
            .collect()
    }

    /// The fold, held to the recording. The oracle's `MergeCase` calls
    /// `AvatarFactoryModule.MergeNowWearing` (1370-1410) with a set it built and a
    /// list of `AvatarWearingArgs.Wearable` rows, and records the set's own width
    /// and rows, the list, and the `changed` its `SameItemIds` (1412-1428)
    /// answered. Each case here folds the same list into the same set through
    /// [`merge_now_wearing`] and holds it to all three.
    ///
    /// What the cases separate is the four things a fold can get wrong and still
    /// look right: a partial list deleting the slots it does not name
    /// (`a-partial-list-deletes-nothing`), a listed slot appending instead of
    /// replacing (`a-listed-slot-is-replaced-not-appended`), an asset carried over
    /// being read as a change (`an-asset-carries-over-and-is-not-a-change`, whose
    /// `changed` is false), and a slot past the set's own width failing to grow it
    /// (`a-universal-slot-grows-the-set`, `a-slot-past-a-short-set`, `a-null-set`).
    /// `six-items-in-one-slot-keep-five` is the five-per-slot cap, and
    /// `a-zero-item-clears-its-slot` beside `a-zero-alongside-an-item-is-not-a-clear`
    /// is what a zero row does and does not mean.
    #[test]
    fn the_fold_matches_the_pinned_merge() {
        let fixture = viewer_bakes_fixture();
        let cases = fixture["is_now_wearing"]["merge"].as_array().unwrap();
        assert!(!cases.is_empty(), "the recording carries merge cases");
        for case in cases {
            let name = case["name"].as_str().unwrap();
            let existing = layers_from(
                &case["stored"],
                case["stored_len"].as_u64().unwrap() as usize,
            );
            assert_eq!(
                rows_of(&existing),
                recorded_rows(&case["stored"]),
                "{name}: the set rebuilt from the recording is not the set the pin folded into"
            );
            let now: Vec<Wearing> = case["listed"]
                .as_array()
                .unwrap()
                .iter()
                .map(|row| Wearing {
                    item: id(row["item"].as_str().unwrap()),
                    slot: row["type"].as_u64().unwrap() as u8,
                })
                .collect();

            let (merged, changed) = merge_now_wearing(&existing, &now);
            assert_eq!(
                changed,
                case["changed"].as_bool().unwrap(),
                "{name}: whether the pin called it a change"
            );
            assert_eq!(
                merged.len(),
                case["merged_len"].as_u64().unwrap() as usize,
                "{name}: the width the pin merged to"
            );
            assert_eq!(
                rows_of(&merged),
                recorded_rows(&case["merged"]),
                "{name}: the rows the pin merged to"
            );
        }
    }
}
