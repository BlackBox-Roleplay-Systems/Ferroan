// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The gatekeeper's server half at the pin's four decisions and against the
//! bytes `fixtures/hg-baseline/baselines.json` records (Q37a2a).
//!
//! The harness sent the same three `link_region` requests to each grid of the
//! pair and recorded the pin's C# answer to each, six replies in all, and this
//! module replays all six through [`Gatekeeper::link_local_region`] and
//! [`link_region_reply`], comparing the serialized bytes. What the comparison
//! witnesses is the reply document: the member set, the capitalised `result`
//! pair, the ordinal member order the serializer writes, the empty image as a
//! self-closing `<string />`, and the image URL's construction from the row's
//! server URI.
//!
//! What it does not witness is the row the pin had. The fixture records the
//! `regions` dump as a TSV whose columns this module does not decode, so the
//! row below is built from the values the recorded reply itself names — the
//! region's UUID, its handle and the two sizes — and the two independent
//! checks that those values are the row's are the handle's arithmetic
//! (`uints_to_long(256512, 256000)` is the recorded `1101710651287552`, and
//! `256512` and `256000` are the dump's two position cells) and the image URL,
//! which the pin builds from the row's server URI and a dash-free UUID.

use std::sync::{Arc, Mutex};

use ferroan_config::Config;
use ferroan_http::{ReplyBody, serialize_reply};
use uuid::Uuid;

use crate::regions::{RegionData, RegionFlag, RegionFuture, RegionStore};

use super::super::service::{GridService, GridSettings, SystemClock, row_flags};
use super::super::wire::{region_fields, uints_to_long};
use super::*;

/// The pair grid a's recorded gatekeeper URL, from the fixture's
/// `[Hypergrid] GatekeeperURI` and the `external_name` its three replies carry.
const GATEKEEPER: &str = "http://127.0.0.1:9010";

/// Grid a's own region, as the recorded reply and the `regions` dump name it.
const REGION_ID: &str = "9f2c6a81-3d47-4e59-b862-1c7f0a95e2d4";
const REGION_HANDLE: u64 = 1101710651287552;
const SERVER_URI: &str = "http://127.0.0.1:9012/";

/// Pair grid b's own region, its gatekeeper URL, and the one row this module
/// adds that the fixture does not record: the gateway region the
/// default-hypergrid branch answers, which needs an id of its own so it does not
/// replace the row above.
const PARTNER_ID: &str = "b7d4e2f9-5c18-4a63-9e07-2f8b1d64a3c5";
const PARTNER_HANDLE: u64 = 1103909674543104;
const PARTNER_GATEKEEPER: &str = "http://127.0.0.1:9013";
const GATEWAY_ID: &str = "e4b18f20-6a93-47cd-93f1-05d2c8ab6174";

fn config(gatekeeper_uri: &str, extra: &str) -> Config {
    let mut config = Config::default();
    config.set("GridService", "LocalServiceModule", "GridService");
    config.set(
        "GatekeeperService",
        "GridService",
        "OpenSim.Services.GridService.dll",
    );
    config.set(
        "GatekeeperService",
        "PresenceService",
        "OpenSim.Services.PresenceService.dll",
    );
    config.set("Hypergrid", "GatekeeperURI", gatekeeper_uri);
    for (section, key, value) in extra
        .lines()
        .filter_map(|line| line.split_once('='))
        .map(|(left, right)| ("GatekeeperService", left.trim(), right.trim()))
    {
        config.set(section, key, value);
    }
    config
}

/// The regions table the gatekeepers under test read: a `RegionStore` double,
/// as `grid::service`'s own double is, and not the Null provider. The provider
/// answers a flag list from the process-wide instance unless the instance it was
/// handed is a static one, and a module that constructs one would leave the two
/// tests elsewhere in this binary that assert no test constructs a shared
/// provider red. This double holds its rows in itself, so no test races another
/// and each test's rows are the rows its own gatekeeper reads.
#[derive(Default)]
struct RowStore(Mutex<Vec<Arc<RegionData>>>);

impl RegionStore for RowStore {
    fn store(&self, row: Arc<RegionData>) -> RegionFuture<'_, bool> {
        let mut rows = self.0.lock().expect("the rows lock");
        match rows
            .iter()
            .position(|held| held.region_id() == row.region_id())
        {
            Some(at) => rows[at] = row,
            None => rows.push(row),
        }
        Box::pin(async { Ok(true) })
    }

    fn get_by_id(
        &self,
        region_id: Uuid,
        _scope: Uuid,
    ) -> RegionFuture<'_, Option<Arc<RegionData>>> {
        let rows = self.0.lock().expect("the rows lock");
        let found = rows
            .iter()
            .find(|row| row.region_id() == region_id)
            .cloned();
        Box::pin(async move { Ok(found) })
    }

    /// `GetSpecific` (`MySQLRegionData.cs` 84) is an equality comparison the
    /// database's collation answers case-insensitively, and the pin's name
    /// lookups reach it through `RegionURI`'s name, so the double folds both
    /// sides as MySQL would.
    fn get_specific<'a>(
        &'a self,
        name: &'a str,
        _scope: Uuid,
    ) -> RegionFuture<'a, Option<Arc<RegionData>>> {
        let folded = name.to_lowercase();
        let rows = self.0.lock().expect("the rows lock");
        let found = rows
            .iter()
            .find(|row| row.region_name().to_lowercase() == folded)
            .cloned();
        Box::pin(async move { Ok(found) })
    }

    /// The private `Get(int regionFlags, UUID ScopeID)`
    /// (`MySQLRegionData.cs` 403), which the five list methods all call: the
    /// rows whose `flags` cell carries the requested bit.
    fn get_flagged(
        &self,
        flag: RegionFlag,
        _scope: Uuid,
    ) -> RegionFuture<'_, Vec<Arc<RegionData>>> {
        let bit = flag.as_bits();
        let rows = self.0.lock().expect("the rows lock");
        let found = rows
            .iter()
            .filter(|row| row_flags(row, "flags").is_ok_and(|value| value & bit != 0))
            .cloned()
            .collect();
        Box::pin(async move { Ok(found) })
    }

    // The four the gatekeeper never calls, answering what the pin's providers
    // answer where nothing matched, so a caller that grows one fails on the
    // answer rather than on a panic.
    fn get_by_name<'a>(
        &'a self,
        _pattern: &'a str,
        _scope: Uuid,
    ) -> RegionFuture<'a, Option<Vec<Arc<RegionData>>>> {
        Box::pin(async { Ok(None) })
    }

    fn get_at(
        &self,
        _pos_x: i32,
        _pos_y: i32,
        _scope: Uuid,
    ) -> RegionFuture<'_, Option<Arc<RegionData>>> {
        Box::pin(async { Ok(None) })
    }

    fn get_range(
        &self,
        _start_x: i32,
        _start_y: i32,
        _end_x: i32,
        _end_y: i32,
        _scope: Uuid,
    ) -> RegionFuture<'_, Vec<Arc<RegionData>>> {
        Box::pin(async { Ok(Vec::new()) })
    }

    fn delete(&self, _region_id: Uuid) -> RegionFuture<'_, bool> {
        Box::pin(async { Ok(false) })
    }
}

fn store() -> Arc<RowStore> {
    Arc::new(RowStore::default())
}

fn service() -> Arc<GridService<RowStore, SystemClock>> {
    grid_on(store())
}

/// One stored row, built the way `register_region` builds one: the region's own
/// pairs, then the two cells `RegionInfo2RegionData` (`GridService.cs` 755–756)
/// adds, then the flags.
async fn store_row(store: &RowStore, region: &GridRegion, flags: i32) {
    let mut data = region_fields(region).expect("the row's own pairs");
    data.insert(
        "regionHandle".to_owned(),
        Some(uints_to_long(region.region_loc_x, region.region_loc_y).to_string()),
    );
    data.insert(
        "owner_uuid".to_owned(),
        Some(region.estate_owner.to_string()),
    );
    data.insert(
        "flags".to_owned(),
        Some((region.region_flags.unwrap_or(0) | flags).to_string()),
    );
    let row = RegionData::new(
        region.region_id,
        region.scope_id,
        region.region_name.clone().unwrap_or_default(),
        region.region_loc_x,
        region.region_loc_y,
        region.region_size_x,
        region.region_size_y,
        data,
    );
    store
        .store(Arc::new(row))
        .await
        .expect("the store takes it");
}

/// Grid a's region, with the four values its recorded reply names and the two
/// position cells the `regions` dump gives.
fn grid_a_region() -> GridRegion {
    GridRegion {
        region_id: Uuid::parse_str(REGION_ID).unwrap(),
        scope_id: Uuid::nil(),
        region_loc_x: 256512,
        region_loc_y: 256000,
        region_size_x: 256,
        region_size_y: 256,
        region_name: Some("Ferroan HG".to_owned()),
        region_flags: Some(RegionFlag::RegionOnline.as_bits()),
        external_host_name: Some("127.0.0.1".to_owned()),
        internal_end_point_port: Some(9012),
        http_port: 9012,
        server_uri: Some(SERVER_URI.to_owned()),
        terrain_image: Uuid::nil(),
        parcel_image: Uuid::nil(),
        access: 13,
        maturity: 0,
        region_secret: Some(Uuid::nil().to_string()),
        estate_owner: Uuid::nil(),
        token: String::new(),
        viewer_local_address: None,
    }
}

fn open(
    config: &Config,
    service: Arc<GridService<RowStore, SystemClock>>,
) -> Gatekeeper<RowStore, SystemClock> {
    Gatekeeper::open(config, service).expect("the section the fixture records")
}

fn grid_on(store: Arc<RowStore>) -> Arc<GridService<RowStore, SystemClock>> {
    Arc::new(GridService::new(
        store,
        Arc::new(SystemClock),
        GridSettings::default(),
        Vec::new(),
    ))
}

/// Every `link_region` reply the fixture records, both grids of the pair and all
/// three probes of each, decoded from its hex and compared as the bytes the
/// handler writes.
///
/// Each grid runs over a store of its own holding the one row its `regions` dump
/// gives it, under its own `[Hypergrid] GatekeeperURI`, so what the six
/// comparisons between them witness is the two grids' URL, position, port and
/// name cells and nothing the port invents. Neither grid's dump carries a
/// default hypergrid region, which is what the third probe of each needs to
/// reach the setup refusal.
#[tokio::test]
async fn the_gatekeeper_answers_the_recorded_replies() {
    // Pair grid b's own region, as its `regions` dump gives it: the position
    // cells 257024 and 256000 pack into the recorded handle, and its server URI
    // is the one the recorded image URL carries.
    let mut partner = grid_a_region();
    partner.region_id = Uuid::parse_str(PARTNER_ID).expect("a uuid");
    partner.region_loc_x = 257024;
    partner.region_loc_y = 256000;
    partner.region_name = Some("Ferroan HG Partner".to_owned());
    partner.internal_end_point_port = Some(9015);
    partner.http_port = 9015;
    partner.server_uri = Some("http://127.0.0.1:9015/".to_owned());

    let grids = [
        (0, GATEKEEPER, grid_a_region(), REGION_HANDLE),
        (1, PARTNER_GATEKEEPER, partner, PARTNER_HANDLE),
    ];
    for (grid, gatekeeper_uri, own, handle) in grids {
        let regions = store();
        store_row(&regions, &own, RegionFlag::RegionOnline.as_bits()).await;
        let gatekeeper = open(&config(gatekeeper_uri, ""), grid_on(Arc::clone(&regions)));
        let name = own.region_name.clone().expect("the row has a name");

        // The known name: the row is found, so the four values are the row's and
        // the image URL is built from its server URI.
        let link = gatekeeper
            .link_local_region(&name)
            .await
            .expect("the store answers");
        assert!(link.success);
        assert_eq!(link.reason, "");
        assert_eq!(link.handle, handle, "the dump's own handle");
        assert_eq!(reply_bytes(&link), fixture_reply(0, grid), "the known name");

        // The unknown name: the defaults stand and the reason names the lookup.
        let link = gatekeeper
            .link_local_region("No Such Region")
            .await
            .expect("the store answers");
        assert!(!link.success);
        assert_eq!(link.reason, "Region not found");
        assert_eq!(
            reply_bytes(&link),
            fixture_reply(1, grid),
            "the unknown name"
        );

        // The empty name: no default hypergrid region is stored, so the grid
        // setup refusal fires and the URL carries no name.
        let link = gatekeeper
            .link_local_region("")
            .await
            .expect("the store answers");
        assert!(!link.success);
        assert_eq!(
            link.reason,
            "Grid setup problem. Try specifying a particular region here."
        );
        assert_eq!(reply_bytes(&link), fixture_reply(2, grid), "the empty name");
    }
}

/// The pin's four decisions in `LinkLocalRegion` (246–282) and
/// `GetHyperlinkRegion` (288–301), over a regions table that carries a default
/// hypergrid region as a grid configured with one does.
#[tokio::test]
async fn the_gatekeeper_answers_the_pins_four_branches() {
    let regions = store();
    let region = grid_a_region();
    store_row(&regions, &region, RegionFlag::RegionOnline.as_bits()).await;

    let mut gateway = grid_a_region();
    gateway.region_id = Uuid::parse_str(GATEWAY_ID).expect("a uuid");
    gateway.region_loc_x = 256000;
    gateway.region_loc_y = 256000;
    gateway.region_name = Some("Gateway".to_owned());
    store_row(
        &regions,
        &gateway,
        RegionFlag::DefaultHgRegion.as_bits() | RegionFlag::RegionOnline.as_bits(),
    )
    .await;

    let service = grid_on(Arc::clone(&regions));

    // Teleports to any region on, a name that is not there: the reason names
    // the lookup and nothing else is touched.
    let gatekeeper = open(&config(GATEKEEPER, ""), Arc::clone(&service));
    let link = gatekeeper
        .link_local_region("No Such Region")
        .await
        .expect("the store answers");
    assert!(!link.success && link.handle == 0 && link.size_x == 256);

    // Off: a name is not looked up at all, the first default hypergrid region
    // is answered, and it becomes the gateway region.
    let off = open(
        &config(GATEKEEPER, "AllowTeleportsToAnyRegion = false"),
        Arc::clone(&service),
    );
    let link = off
        .link_local_region("Ferroan HG")
        .await
        .expect("the store answers");
    assert!(link.success);
    assert_eq!(link.region_id, gateway.region_id);
    assert_eq!(link.handle, uints_to_long(256000, 256000));
    assert!(
        link.region_image
            .ends_with(&format!("regionImage{}", gateway.region_id.simple()))
    );

    // And `GetHyperlinkRegion` then answers that region with the message.
    let (gateway_answered, message) = off
        .get_hyperlink_region(Uuid::nil(), Uuid::nil(), None)
        .await
        .expect("the store answers");
    assert_eq!(
        gateway_answered.as_ref().map(|r| r.region_id),
        Some(gateway.region_id)
    );
    assert_eq!(
        message.as_deref(),
        Some("Teleporting to the default region.")
    );

    // On and a name that is there: the row's own four values.
    let link = gatekeeper
        .link_local_region("Ferroan HG")
        .await
        .expect("the store answers");
    assert_eq!(link.region_id, region.region_id);
    assert_eq!(link.handle, REGION_HANDLE);
    assert_eq!(
        link.region_image,
        format!(
            "{SERVER_URI}index.php?method=regionImage{plain}",
            plain = REGION_ID.replace('-', "")
        )
    );

    // Teleports off and no gateway region named yet: the pin's log line at
    // 293–295 reads three fields of a null region, so the answer is the fault.
    let empty = Gatekeeper::open(
        &config(GATEKEEPER, "AllowTeleportsToAnyRegion = false"),
        grid_on(store()),
    )
    .expect("the section the fixture records");
    assert!(
        empty
            .get_hyperlink_region(Uuid::nil(), Uuid::nil(), None)
            .await
            .is_err()
    );
}

/// The value the root dispatch writes into the recorded envelope.
fn reply_bytes(link: &LocalLink) -> Vec<u8> {
    serialize_reply(&ReplyBody::Param(link_region_reply(link)))
}

/// One reply the fixture records for one grid of the pair, in the order the
/// harness recorded the three probes. The bytes are the file's; this module
/// does not restate them.
fn fixture_reply(index: usize, grid: usize) -> Vec<u8> {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/hg-baseline/baselines.json"
    );
    let value: serde_json::Value =
        serde_json::from_slice(&std::fs::read(path).expect("the fixture"))
            .expect("the fixture is JSON");
    let probes = value["grids"][grid]["gatekeeper"]
        .as_array()
        .expect("the grid's probes");
    let labels = [
        "link_region known name",
        "link_region unknown name",
        "link_region empty name",
    ];
    assert_eq!(
        probes[index]["label"].as_str().expect("a label"),
        labels[index],
        "the fixture's probe order"
    );
    unhex(probes[index]["reply"].as_str().expect("a recorded reply"))
}

fn unhex(text: &str) -> Vec<u8> {
    text.as_bytes()
        .chunks(2)
        .map(|pair| {
            u8::from_str_radix(std::str::from_utf8(pair).expect("a hex pair"), 16).expect("hex")
        })
        .collect()
}

/// The constructor's refusals (95–96, 106–107, 123).
#[test]
fn the_constructor_refuses_the_configurations_the_pin_refuses() {
    let service = service();

    let no_section = Config::default();
    assert!(matches!(
        Gatekeeper::open(&no_section, Arc::clone(&service)),
        Err(GatekeeperError::NoSection)
    ));

    let mut no_presence = Config::default();
    no_presence.set(
        "GatekeeperService",
        "GridService",
        "OpenSim.Services.GridService.dll",
    );
    no_presence.set("Hypergrid", "GatekeeperURI", GATEKEEPER);
    assert!(matches!(
        Gatekeeper::open(&no_presence, Arc::clone(&service)),
        Err(GatekeeperError::Incomplete)
    ));

    let invalid = config("not a host", "");
    assert!(matches!(
        Gatekeeper::open(&invalid, Arc::clone(&service)),
        Err(GatekeeperError::InvalidGatekeeperUri)
    ));

    // An empty `GatekeeperURI` falls through to `ExternalName`, and an empty
    // one there is the pin's `OSHHTPHost("")`, which is not a valid host.
    let empty = config("", "ExternalName =");
    assert!(matches!(
        Gatekeeper::open(&empty, Arc::clone(&service)),
        Err(GatekeeperError::InvalidGatekeeperUri)
    ));
}

/// `GetHyperlinkRegion` (303–323) under the gatekeeper's own scope, and the two
/// reply documents `GetRegionCore` (178–199) writes.
///
/// The fixture records no `get_region` probe, so no capture witnesses this
/// document: the member names, their order and the lowercase `result` value are
/// read off the pin's hashtable, and nothing here is compared against a byte
/// string the C# side wrote.
#[tokio::test]
async fn get_region_answers_the_row_and_the_message_with_it() {
    let regions = store();
    let region = grid_a_region();
    store_row(&regions, &region, RegionFlag::RegionOnline.as_bits()).await;
    let gatekeeper = open(&config(GATEKEEPER, ""), grid_on(Arc::clone(&regions)));

    let (found, message) = gatekeeper
        .get_hyperlink_region(region.region_id, Uuid::nil(), None)
        .await
        .expect("the store answers");
    assert!(message.is_none());
    assert_eq!(found.as_ref().map(|r| r.region_id), Some(region.region_id));

    let (missing, missing_message) = gatekeeper
        .get_hyperlink_region(Uuid::nil(), Uuid::nil(), None)
        .await
        .expect("the store answers");
    assert!(missing.is_none());
    assert_eq!(
        missing_message.as_deref(),
        Some("The teleport destination could not be found.")
    );

    // The two documents write the `result` value differently and neither stands
    // in for the other: `GetRegionCore` writes the literals `true` and `false`,
    // and `LinkRegionRequest` writes `success.ToString()`, so `True`.
    let XmlValue::Struct(members) = &get_region_reply(found.as_ref(), message.as_deref()) else {
        panic!("a struct");
    };
    let names: Vec<&str> = members.keys().map(String::as_str).collect();
    assert_eq!(
        names,
        [
            "result",
            "uuid",
            "x",
            "y",
            "size_x",
            "size_y",
            "region_name",
            "hostname",
            "http_port",
            "internal_port",
            "server_uri"
        ]
    );
    assert_eq!(members["result"], XmlValue::Text("true".to_owned()));
    assert_eq!(
        members["server_uri"],
        XmlValue::Text(SERVER_URI.to_owned()),
        "the setter appends the slash the row's cell already carries"
    );

    // 194: `regInfo.InternalEndPoint.Port`, which the pin's null endpoint throws
    // on. A row carrying no `serverPort` cell leaves the port null, and the
    // member is then the null `<value />` and not a zero the caller could read
    // as a port.
    let mut no_port = grid_a_region();
    no_port.internal_end_point_port = None;
    let XmlValue::Struct(members) = &get_region_reply(Some(&no_port), None) else {
        panic!("a struct");
    };
    assert_eq!(members["internal_port"], XmlValue::Nil);

    let refusal = get_region_reply(None, Some("The teleport destination could not be found."));
    let XmlValue::Struct(members) = &refusal else {
        panic!("a struct");
    };
    assert_eq!(members["result"], XmlValue::Text("false".to_owned()));
    assert_eq!(members.len(), 2, "result and message, and nothing else");

    // The message is written last and only when there is one (198–199).
    let with_message = get_region_reply(Some(&region), Some("a message"));
    let XmlValue::Struct(members) = &with_message else {
        panic!("a struct");
    };
    let names: Vec<&str> = members.keys().map(String::as_str).collect();
    assert_eq!(names.last(), Some(&"message"));
    assert_eq!(names.len(), 12);
}

/// The link reply's two size members are the two outs the handler was given and
/// not one value written twice (132–139). Every region the fixture records is
/// square, so a recorded reply cannot tell `sizeX` from `sizeY` and this is the
/// only witness that can.
#[test]
fn the_link_reply_carries_both_sizes_as_it_was_given_them() {
    let link = LocalLink {
        region_id: Uuid::nil(),
        handle: 0,
        size_x: 256,
        size_y: 512,
        external_name: String::new(),
        region_image: String::new(),
        success: true,
        reason: String::new(),
    };
    let XmlValue::Struct(members) = &link_region_reply(&link) else {
        panic!("a struct");
    };
    assert_eq!(members["size_x"], XmlValue::Text("256".to_owned()));
    assert_eq!(members["size_y"], XmlValue::Text("512".to_owned()));
}

/// The section list is the gatekeeper's own (114): `[GatekeeperService]
/// GatekeeperURI` answers where `GridInfo`'s three sections would not, and the
/// last present section wins over an earlier one.
#[test]
fn the_gatekeeper_reads_its_own_three_sections() {
    let service = service();
    let mut own = config("", "ExternalName = http://127.0.0.1:9010/");
    own.set("GridService", "GatekeeperURI", "http://127.0.0.1:9099");
    own.set(
        "GatekeeperService",
        "GatekeeperURI",
        "http://127.0.0.1:9098",
    );
    let gatekeeper = Gatekeeper::open(&own, Arc::clone(&service)).expect("a valid host");
    assert_eq!(gatekeeper.gatekeeper_url(), "http://127.0.0.1:9098/");

    // `[Const, Startup]` as one section name is what the pin's array holds and
    // no parsed ini does, so `[Const]` and `[Startup]` answer nothing here.
    let mut split = config("", "");
    split.set("Const", "GatekeeperURI", "http://127.0.0.1:9097");
    split.set("Startup", "GatekeeperURI", "http://127.0.0.1:9096");
    assert!(matches!(
        Gatekeeper::open(&split, service),
        Err(GatekeeperError::InvalidGatekeeperUri)
    ));
}

/// `ScopeID` (109–110) is read with `UUID.TryParse`, so a value that does not
/// parse leaves the zero UUID and the lookup goes on under it.
#[test]
fn a_scope_id_that_does_not_parse_leaves_the_zero_uuid() {
    let unparseable = config(GATEKEEPER, "ScopeID = not-a-uuid");
    let gatekeeper = open(&unparseable, service());
    assert_eq!(gatekeeper.scope, Uuid::nil());

    let parsed = config(GATEKEEPER, "ScopeID = 00000000-0000-0000-0000-000000000001");
    let gatekeeper = open(&parsed, service());
    assert_ne!(gatekeeper.scope, Uuid::nil());
}

/// The pin's `UUID.TryParse` strips surrounding ASCII spaces, so a padded
/// value resolves under it; Rust's `Uuid::parse_str` refuses the same value,
/// which would leave the zero UUID standing and the lookup go on under the
/// wrong scope. The helper's own trim cannot carry the padding, so the value
/// is set directly, the string a quoted ini value reaches the read as.
#[test]
fn a_space_padded_scope_id_resolves_under_the_pins_rule() {
    let mut padded = config(GATEKEEPER, "");
    padded.set(
        "GatekeeperService",
        "ScopeID",
        " 00000000-0000-0000-0000-000000000001 ",
    );
    let gatekeeper = open(&padded, service());
    assert_eq!(
        gatekeeper.scope,
        Uuid::parse_str("00000000-0000-0000-0000-000000000001").expect("a uuid")
    );
}

/// `request_get_region` reads the two uuid members under the pin's two
/// grammars (164–173): `region_uuid` through `UUID.TryParse`, which resolves a
/// space-padded value Rust's `Uuid::parse_str` refuses into the zero, and
/// `agent_id` through `UUID.Parse`, the constructor rule, which reads the body
/// and ignores a tail the parser would refuse.
#[test]
fn the_get_region_request_uuids_carry_the_pins_grammars() {
    let mut members = indexmap::IndexMap::new();
    members.insert(
        "region_uuid".to_owned(),
        XmlValue::Text(" 00000000-0000-0000-0000-000000000001 ".to_owned()),
    );
    members.insert(
        "agent_id".to_owned(),
        XmlValue::Text("00000000-0000-0000-0000-000000000002 tail".to_owned()),
    );
    let call = RootCall {
        params: vec![XmlValue::Struct(members)],
        peer: "127.0.0.1:9010".parse().expect("an address"),
        marked: false,
        xff: None,
    };
    let request = request_get_region(&call).expect("a struct param");
    assert_eq!(
        request.region_uuid,
        Uuid::parse_str("00000000-0000-0000-0000-000000000001").expect("a uuid")
    );
    assert_eq!(
        request.agent_id,
        Uuid::parse_str("00000000-0000-0000-0000-000000000002").expect("a uuid")
    );
}
