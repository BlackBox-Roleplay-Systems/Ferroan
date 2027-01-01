// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q899 (P5.47c1) replayed against the pin's own row:
//! `fixtures/outfit/outfits.txt`, written by `tools/outfit-oracle` from the
//! pin's `AvatarAppearance` at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`
//! — the wide copy at 256-294, `Pack` at 781-869 under the default
//! `EntityTransferContext`, and `Unpack` at 939-1069 over the document
//! `BotPersistenceManager.cs` 294-310 writes into `persistent_bots.appearance_data`.
//!
//! Two halves are compared here and neither is a round trip through this
//! crate's own encoder. The first is the read: the pin's serialized row is fed
//! to [`unpack`] and the ids it answers are compared with the ids the same
//! recording carries as `layer` and `attachpoint` lines, which came off the
//! `AvatarAppearance` the row was packed from and not off the row. So a row the
//! pin wrote and Ferroan reads is witnessed, and a read that dropped a layer or
//! reordered an attachment reddens. The pin's own `Unpack` answered the same
//! document and its answers are in the file too, so the comparison has three
//! sides and not two.
//!
//! The second is the write: a look built from those same recorded ids and the
//! pin's own `te8` and `visualparams` bytes is packed by [`pack`], and the key
//! order, the two binaries byte for byte and the ids are compared with the
//! pin's document, both sides read out of their own document by one helper.
//! `pack` writes `serial`, `height`, `aphz`, `wearables`, `te8`, `visualparams`
//! and `attachments` — the PV8 branch, which the default context takes because
//! `VersionInfo.SimulationServiceVersionSupportedMax` is 0.8
//! (`EntityTransferContext.cs` 34-40, `VersionInfo.cs` 79) — and carries no
//! `wrbls8` because fifteen layers is not past `MAXWEARABLE_PV7`. The fixture
//! is what shows that: a port writing the PV7 `textures` face list, or a
//! `wrbls8` it did not need, or an attachment map with its keys in another
//! order, fails here and passes every test written from the same reading. Two
//! key orders are compared and not one — the document's own, and each
//! attachment record's three — because the ids are read out of both sides by
//! name and only the order tells those two writers apart.
//!
//! Two outfits differ in one wearable layer and one attachment record and the
//! recording runs them through save, change and change back, so two of the tests
//! are the ones the brief asks for: the change differs from the save in exactly
//! one layer and one record and not in anything else, and the change back is the
//! save byte for byte. `tools/outfit-oracle` asserts the same comparison itself
//! and throws rather than recording a copy that lost an id, so the flag at the
//! end of the file is the C# run's verdict and not this file's. A third outfit
//! reaches its points 6, 4 and 8 out of ascending order and lifts two of them
//! before wearing them again, and its case carries the one figure here a sorted
//! walk cannot answer: the pin enumerates 8, 4, 6 and a read that ordered the
//! points by value answers 4, 6, 8 against the same document.
//!
//! What the recording cannot carry, and is not claimed to. The pin's
//! `AvatarAppearance` default constructor fills six wearable slots
//! (`SetDefaultWearables` 327-330) and Ferroan's `Outfit::default` is the empty
//! pair, standing in for the defaults as `crate::bot::empty_appearance` records
//! (Q631); the fixture's fifteen layers with six of them filled are the pin's
//! and not Ferroan's. `AvatarLook` carries no serial and no cache, so `pack` is
//! handed `Imported::default` here and writes the zero an appearance Ferroan
//! built never set and neither cache key. The recording witnesses that both
//! absences are the pin's own and not only this crate's: every case's `serial`
//! line is `default_serial`' zero and its document carries no `bakedcache` and
//! no `bc8` because its `m_cacheitems` is null (845-853), so `unpack` reading
//! them back as `None` is a comparison of two values. A row that does carry
//! either is not in this fixture and is read in
//! `the_imported_serial_and_cache_survive_the_load_and_the_save` in
//! `crates/ferroan-scene/src/appearance_data.rs`, which Q899 FIX 5 added.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use ferroan_llsd::{Llsd, Map, from_xml};
use ferroan_scene::AvatarLook;
use ferroan_scene::appearance_data::{Imported, pack, unpack};
use ferroan_scene::outfit::{AppearanceItem, AttachmentRecord, Outfit, wearable_layers};
use uuid::Uuid;

const RECORDING: &str = include_str!("../../../fixtures/outfit/outfits.txt");

/// One `case` block of the recording: the ids the wide copy carries, the LLSD
/// its `Pack` produced, and what the pin's own `Unpack` read back out of it.
/// Every count is the line the program wrote and every list is built from the
/// lines under it, so a fixture that lost a block or gained a key reddens here
/// rather than comparing an empty list against an empty list.
#[derive(Default)]
struct Case {
    name: &'static str,
    serial: i32,
    height: f32,
    hover: f32,
    visual_params: usize,
    /// The `layers` count and the `layer` lines beneath it.
    layer_count: usize,
    layers: Vec<Vec<AppearanceItem>>,
    /// The `attach` count and the `attachpoint` lines beneath it.
    attach_count: usize,
    attaches: Vec<AttachmentRecord>,
    /// The row `Pack` produced and `SerializeLLSDXmlString` wrote.
    xml: &'static str,
    /// The `unpack_layers` count and the `unpack_layer` lines beneath it.
    reread_layer_count: usize,
    reread: Vec<Vec<AppearanceItem>>,
    /// The `unpack_attach` count and the `unpack_attachpoint` lines beneath it.
    reread_attach_count: usize,
    reread_attaches: Vec<AttachmentRecord>,
    reread_height: f32,
}

fn cases() -> Vec<Case> {
    let mut out = Vec::new();
    let mut current: Option<Case> = None;
    let mut default_layers = 0usize;
    let mut default_serial = -1i32;
    let mut bakes = 0usize;
    for line in RECORDING.lines() {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (head, rest) = line.split_once(' ').unwrap_or((line, ""));
        match head {
            "case" => {
                if let Some(finished) = current.take() {
                    out.push(finished);
                }
                current = Some(Case {
                    name: rest,
                    ..Default::default()
                });
            }
            // The three figures off the bare constructor, which decide whether
            // `Pack` takes its early return at 788-789 and writes no
            // `wearables` at all.
            "default_layers" => default_layers = word(rest).parse().unwrap(),
            "default_bakes" => bakes = word(rest).parse().unwrap(),
            "default_serial" => default_serial = word(rest).parse().unwrap(),
            "change_back_matches_save" => assert_eq!(word(rest), "true"),
            "layer" => {
                let case = current_case(&mut current);
                let (index, items) = ids(rest);
                case.layers.resize(index + 1, Vec::new());
                case.layers[index] = items;
            }
            "unpack_layer" => {
                let case = current_case(&mut current);
                let (index, items) = ids(rest);
                case.reread.resize(index + 1, Vec::new());
                case.reread[index] = items;
            }
            "attachpoint" => current_case(&mut current).attaches.push(record(rest)),
            "unpack_attachpoint" => current_case(&mut current)
                .reread_attaches
                .push(record(rest)),
            "layers" => current_case(&mut current).layer_count = word(rest).parse().unwrap(),
            "attach" => current_case(&mut current).attach_count = word(rest).parse().unwrap(),
            "unpack_layers" => {
                current_case(&mut current).reread_layer_count = word(rest).parse().unwrap();
            }
            "unpack_attach" => {
                current_case(&mut current).reread_attach_count = word(rest).parse().unwrap();
            }
            "serial" => current_case(&mut current).serial = word(rest).parse().unwrap(),
            "height" => current_case(&mut current).height = word(rest).parse().unwrap(),
            "aphz" => current_case(&mut current).hover = word(rest).parse().unwrap(),
            "visual_params" => {
                current_case(&mut current).visual_params = word(rest).parse().unwrap();
            }
            "unpack_height" => {
                current_case(&mut current).reread_height = word(rest).parse().unwrap()
            }
            "xml" => current_case(&mut current).xml = rest,
            other => panic!("the recording carries an unhandled key: {other}"),
        }
    }
    if let Some(finished) = current.take() {
        out.push(finished);
    }
    assert_eq!(out.len(), 4, "the recording carries four cases");
    assert!(
        bakes > 0,
        "the bare constructor's texture bakes to bytes, so `Pack` does not take its early return"
    );
    for case in &out {
        assert!(!case.xml.is_empty(), "case {} carries its row", case.name);
        assert_eq!(
            case.layer_count, default_layers,
            "case {}: the wide copy carries every layer the bare constructor does",
            case.name
        );
        assert_eq!(case.serial, default_serial, "case {}", case.name);
        assert_eq!(
            case.layer_count,
            case.layers.len(),
            "case {}: every layer the count names is in the file",
            case.name
        );
        assert_eq!(
            case.reread_layer_count,
            case.reread.len(),
            "case {}: every layer the pin's read answered is in the file",
            case.name
        );
        assert_eq!(case.attach_count, case.attaches.len(), "case {}", case.name);
        assert_eq!(
            case.reread_attach_count,
            case.reread_attaches.len(),
            "case {}",
            case.name
        );
    }
    out
}

/// The case under construction, which every key but the three header figures
/// and the trailing flag belongs to.
fn current_case(current: &mut Option<Case>) -> &mut Case {
    current.get_or_insert_with(|| Case {
        name: "an unnamed case",
        ..Default::default()
    })
}

/// The first word of a recording line's value.
fn word(rest: &str) -> &str {
    rest.trim()
}

/// One `layer` or `unpack_layer` value: its index and its item:asset pairs.
fn ids(rest: &str) -> (usize, Vec<AppearanceItem>) {
    let mut words = rest.split(' ');
    let index = words.next().unwrap().parse().unwrap();
    let items = words.map(pair).collect();
    (index, items)
}

/// One `item:asset` pair.
fn pair(text: &str) -> AppearanceItem {
    let (item, asset) = text.split_once(':').unwrap();
    AppearanceItem {
        item: Uuid::parse_str(item).unwrap(),
        asset: Uuid::parse_str(asset).unwrap(),
    }
}

/// One `attachpoint` or `unpack_attachpoint` value.
fn record(rest: &str) -> AttachmentRecord {
    let mut words = rest.split(' ');
    let point = words.next().unwrap().parse().unwrap();
    let item = pair(words.next().unwrap());
    AttachmentRecord {
        point,
        item: item.item,
        asset: item.asset,
    }
}

/// The look the recording's row describes, built from the ids the pin's copy
/// carried and the pin's own two binaries, so [`pack`] is compared against the
/// pin's document and not against itself.
fn look_from(case: &Case) -> AvatarLook {
    let visual_params = binary(case.xml.as_bytes(), "visualparams", case.name);
    assert_eq!(
        visual_params.len(),
        case.visual_params,
        "case {}: the recorded parameter count is the row's own",
        case.name
    );
    AvatarLook {
        first_name: "Bot".to_owned(),
        last_name: case.name.to_owned(),
        title: String::new(),
        visual_params,
        texture: binary(case.xml.as_bytes(), "te8", case.name),
        height: case.height,
        hover: case.hover,
        outfit: Outfit {
            wearables: wearable_layers(&case.layers),
            attachments: case.attaches.clone(),
        },
    }
}

/// One of a document's two binaries.
fn binary(bytes: &[u8], key: &str, name: &str) -> Vec<u8> {
    let document = from_xml(bytes).unwrap();
    let map = document.as_map().unwrap();
    match map.get(key) {
        Some(Llsd::Binary(value)) => value.clone(),
        other => panic!("{name}: the row's {key} is not a binary: {other:?}"),
    }
}

/// The top-level keys one document carries, in the order it wrote them.
fn key_order(bytes: &[u8]) -> Vec<String> {
    let document = from_xml(bytes).unwrap();
    document.as_map().unwrap().keys().cloned().collect()
}

/// The layer ids one document's `wearables` and `wrbls8` arrays carry, in the
/// order the pin's `Unpack` concatenates them (978 and 984–985).
fn packed_layers(bytes: &[u8]) -> Vec<Vec<AppearanceItem>> {
    let document = from_xml(bytes).unwrap();
    let map = document.as_map().unwrap();
    let mut layers = Vec::new();
    for key in ["wearables", "wrbls8"] {
        for element in array(map, key) {
            let mut items = Vec::new();
            for worn in element.as_array() {
                let worn = worn.as_map().unwrap();
                items.push(AppearanceItem {
                    item: uuid(worn, "item"),
                    asset: uuid(worn, "asset"),
                });
            }
            layers.push(items);
        }
    }
    layers
}

/// The attachment records one document's `attachments` array carries.
fn packed_attaches(bytes: &[u8]) -> Vec<AttachmentRecord> {
    let document = from_xml(bytes).unwrap();
    let map = document.as_map().unwrap();
    array(map, "attachments")
        .iter()
        .map(|element| {
            let attached = element.as_map().unwrap();
            AttachmentRecord {
                point: integer(attached, "point"),
                item: uuid(attached, "item"),
                asset: uuid(attached, "asset"),
            }
        })
        .collect()
}

/// The keys each of a document's attachment records carries, in the order that
/// document wrote them. [`packed_attaches`] reads the three by name and so
/// cannot see a writer that ordered them differently; the pin's
/// `AvatarAttachment.Pack` writes `point`, `item` and `asset` at 61–63 and the
/// recording carries them in that order, which is the figure this compares.
/// `Map` is an `IndexMap`, so `keys()` is the document's order and not a hash
/// order on either side.
fn attach_key_order(bytes: &[u8]) -> Vec<Vec<String>> {
    let document = from_xml(bytes).unwrap();
    let map = document.as_map().unwrap();
    array(map, "attachments")
        .iter()
        .map(|element| element.as_map().unwrap().keys().cloned().collect())
        .collect()
}

/// One array key of a document, empty where the key is absent.
fn array<'a>(map: &'a Map, key: &str) -> &'a [Llsd] {
    match map.get(key) {
        Some(value) => value.as_array(),
        None => &[],
    }
}

/// One uuid key of a map.
fn uuid(map: &Map, key: &str) -> Uuid {
    match map.get(key) {
        Some(Llsd::Uuid(value)) => *value,
        other => panic!("a {key} key is not a uuid: {other:?}"),
    }
}

/// One integer key of a map.
fn integer(map: &Map, key: &str) -> i32 {
    match map.get(key) {
        Some(Llsd::Integer(value)) => *value,
        other => panic!("a {key} key is not an integer: {other:?}"),
    }
}

/// A row the pin wrote, read back by [`unpack`]: every id the recording carries
/// as a `layer` line comes out of the row unchanged, and so does every record
/// the `attachpoint` lines carry — and the same of what the pin's own `Unpack`
/// answered, which is what makes this a comparison of two readers of one
/// document rather than of one reader against itself.
#[test]
fn the_pins_own_row_reads_back_through_ferroans_unpack() {
    for case in cases() {
        let read = unpack(case.xml.as_bytes())
            .unwrap_or_else(|error| panic!("case {}: {error}", case.name));
        assert_eq!(read.imported.serial, case.serial, "case {}", case.name);
        assert_eq!(
            read.imported.baked_cache, None,
            "case {}: the pin's own `m_cacheitems` is null, so its row carries \
             neither cache key and the read answers the null the field \
             declaration leaves (70)",
            case.name
        );
        assert_eq!(read.height, case.height, "case {}", case.name);
        assert_eq!(read.hover, case.hover, "case {}", case.name);
        assert_eq!(
            read.visual_params.len(),
            case.visual_params,
            "case {}",
            case.name
        );
        assert_eq!(
            read.outfit.wearables.len(),
            case.layer_count,
            "case {}: the row answers every layer the pin wrote",
            case.name
        );
        for (index, (layer, ids)) in read.outfit.wearables.iter().zip(&case.layers).enumerate() {
            assert_eq!(
                layer.items(),
                ids.as_slice(),
                "case {}: layer {index} keeps the pin's item and asset ids in \
                 the pin's order",
                case.name
            );
        }
        assert_eq!(
            read.outfit.attachments, case.attaches,
            "case {}: the records come back point by point",
            case.name
        );
        assert_eq!(
            read.outfit.wearables.len(),
            case.reread_layer_count,
            "case {}: the pin's own read answered the same number of layers, \
             which is the count `Unpack` resizes to and not the constructor's",
            case.name
        );
        assert_eq!(
            read.outfit.wearables.len(),
            case.reread.len(),
            "case {}",
            case.name
        );
        for (index, (layer, ids)) in read.outfit.wearables.iter().zip(&case.reread).enumerate() {
            assert_eq!(
                layer.items(),
                ids.as_slice(),
                "case {}: layer {index} is what the pin's own read answered",
                case.name
            );
        }
        assert_eq!(
            read.outfit.attachments.len(),
            case.reread_attach_count,
            "case {}",
            case.name
        );
        assert_eq!(
            read.outfit.attachments, case.reread_attaches,
            "case {}: the pin's own read answered the same records",
            case.name
        );
        assert_eq!(read.height, case.reread_height, "case {}", case.name);
    }
}

/// The document [`pack`] writes for the look the recording describes carries the
/// pin's key order, the pin's two binaries and the pin's ids.
#[test]
fn the_key_order_ferroan_packs_is_the_one_the_pin_writes() {
    for case in cases() {
        let look = look_from(&case);
        let mine = pack(&look, &Imported::default());
        let pin_keys = key_order(case.xml.as_bytes());
        let mine_keys = key_order(&mine);
        assert_eq!(
            mine_keys, pin_keys,
            "case {}: the keys, in the order the pin wrote them",
            case.name
        );
        assert!(
            !mine_keys.iter().any(|key| key == "textures"),
            "case {}: the PV8 branch writes `te8` and not the PV7 face list",
            case.name
        );
        assert!(
            !pin_keys.iter().any(|key| key == "textures"),
            "case {}: and the pin's row carries none either",
            case.name
        );
        // The two binaries, taken out of both documents by the same reading and
        // held byte for byte. `look_from` feeds `pack` the pin's own two, so
        // this is the write's half of the comparison and not the look's: a
        // `pack` that swapped `te8` and `visualparams`, wrote one under the
        // other's key, or dropped bytes off either passes the key order above
        // and reddens here.
        for key in ["te8", "visualparams"] {
            assert_eq!(
                binary(&mine, key, case.name),
                binary(case.xml.as_bytes(), key, case.name),
                "case {}: `{key}` is the pin's own bytes",
                case.name
            );
        }
        assert_eq!(
            packed_layers(&mine),
            case.layers,
            "case {}: every layer and every id",
            case.name
        );
        assert_eq!(
            packed_attaches(&mine),
            case.attaches,
            "case {}: point, item and asset",
            case.name
        );
        // The attachment records' own key order, which the comparison above
        // reads by name and so cannot see: a `pack` that wrote `item` before
        // `point`, or `asset` first, carries the same three values under the
        // same three keys and passes every assertion above and in the file.
        // The pin writes them at `AvatarAttachment.Pack` 61–63 and the
        // recording carries them in that order, so this is the write's order
        // and not a figure this test chose.
        assert_eq!(
            attach_key_order(&mine),
            attach_key_order(case.xml.as_bytes()),
            "case {}: every attachment record's keys, in the order the pin wrote them",
            case.name
        );
    }
}

/// The two outfits differ in exactly one wearable layer and exactly one
/// attachment record, which is the difference the brief asks the recording to
/// carry — and the vacuity guard for both tests above: a comparison of two
/// identical appearances would pass them without witnessing anything.
#[test]
fn the_two_outfits_differ_in_one_layer_and_one_record() {
    let cases = cases();
    let save = &cases[0];
    let change = &cases[1];
    assert_eq!(save.name, "save");
    assert_eq!(change.name, "change");

    let differing: Vec<usize> = save
        .layers
        .iter()
        .zip(&change.layers)
        .enumerate()
        .filter(|(_, (a, b))| a != b)
        .map(|(index, _)| index)
        .collect();
    assert_eq!(
        differing,
        vec![4],
        "the SHIRT layer is the only one that differs"
    );
    assert_ne!(
        save.layers[4], change.layers[4],
        "and it differs, so the comparison above is not between two copies"
    );

    let changed_points: Vec<i32> = save
        .attaches
        .iter()
        .zip(&change.attaches)
        .filter(|(a, b)| a != b)
        .map(|(a, _)| a.point)
        .collect();
    assert_eq!(
        changed_points,
        vec![4],
        "attach point 4 is the only record that differs"
    );
    assert_eq!(save.attaches.len(), 2);
    assert_eq!(change.attaches.len(), 2);
    assert_eq!(
        save.attaches[1], change.attaches[1],
        "and the record at point 6 is the same in both outfits"
    );
}

/// The change back is the save: the same row byte for byte, which is the
/// comparison `tools/outfit-oracle` makes itself and throws on.
#[test]
fn the_change_back_is_the_save_byte_for_byte() {
    let cases = cases();
    let save = &cases[0];
    let back = &cases[2];
    assert_eq!(back.name, "change-back");
    assert_eq!(
        back.xml, save.xml,
        "the row the change back wrote is the row the save wrote"
    );
    assert_eq!(back.layers, save.layers);
    assert_eq!(back.attaches, save.attaches);
}

/// The order case, and the one figure in the recording a sorted walk cannot
/// answer. Outfit C reaches points 6, 4 and 8 out of ascending order and lifts 6
/// and 8 before wearing them again, so the pin's `GetAttachments` (568–580)
/// answers them in the order its dictionary's entry array holds them and not in
/// numeric order: `Remove` (645–646) hands each freed slot back on the
/// dictionary's free list, most recently freed first, so 8 takes the slot 6 left
/// and 6 takes the slot 8 left, and the row carries 8, 4, 6.
///
/// This is the figure the read-back test's sequence assertions compare, and the
/// reason they are not vacuous. On the other three cases every `attachpoint`
/// line is ascending — 4 and then 6 — so a reader that ordered the points by
/// value would answer the same lines and pass all of it; here it answers 4, 6, 8
/// against a document the pin wrote 8, 4, 6. Both sides are the pin's: the row
/// came off `AvatarAppearance`'s own dictionary and its own `Pack`, and the
/// `unpack_attachpoint` lines are what the pin's own `Unpack` answered, which
/// goes back in through `SetAttachment` (1049–1062) and so through the same
/// dictionary a second time.
///
/// What the fixture does not carry is the free list's own rule. The row records
/// one appearance's order, and a single lift and re-wear returns a key to the
/// slot it left under every candidate rule; two pending lifts are what tell a
/// last-in first-out list from a first-free one, and that is measured on the
/// pin's own runtime and recorded in `docs/found/Q899.md`. The model's own
/// witness is `frame::scene_detach::tests::a_lift_returns_its_point_to_its_own_slot_and_a_pair_of_lifts_swap`,
/// whose three cases are the move, the pair of lifts and the clear, and the
/// projection this fixture's rows go through is `crate::outfit::worn_attachments`.
#[test]
fn the_order_case_carries_the_pins_sequence_and_not_a_sorted_one() {
    let cases = cases();
    let order = cases
        .iter()
        .find(|case| case.name == "order")
        .expect("the recording carries an order case");
    let points = |records: &[AttachmentRecord]| -> Vec<i32> {
        records.iter().map(|record| record.point).collect()
    };

    assert_eq!(
        points(&order.attaches),
        vec![8, 4, 6],
        "the row the pin's copy wrote, in the order its dictionary enumerated"
    );
    assert_eq!(
        points(&order.reread_attaches),
        vec![8, 4, 6],
        "and the pin's own read of that row answered the same sequence"
    );
    assert_eq!(
        order.attach_count, 3,
        "one record per point, so no lift left one behind"
    );
    assert_eq!(
        order.reread_attach_count, 3,
        "and the pin's read answered three"
    );

    // The guard for the four assertions above and for the read-back test's two
    // sequence comparisons: the recorded sequence is not the one a sorted walk
    // answers, so those comparisons hold a figure and not a coincidence.
    let mut sorted = order.attaches.clone();
    sorted.sort_by_key(|record| record.point);
    assert_ne!(
        points(&order.attaches),
        points(&sorted),
        "8, 4, 6 is not what a walk in numeric order answers, and the other \
         three cases carry nothing that tells those two readers apart"
    );
}
