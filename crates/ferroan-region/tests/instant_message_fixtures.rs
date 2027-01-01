#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Digest and literal lines from `tools/instant-message-oracle` on .NET 10.0.14.
//!
//! Seven kinds, and two stances — with the second stance now holding five of
//! them. `wire` and `route` are recorded from a model of the pin, because the
//! outbound send reaches services a fixture cannot supply. `inbound`, `deliver`,
//! `send`, `offline` and `offer` are recorded from the pin's own assemblies: the
//! recorder runs `processXMLRPCGridInstantMessage`, subscribes the pin's three
//! instant-message modules — text, inventory transfer and lure — to the scene
//! event manager the way each one's `RegionLoaded` does, and puts a recording
//! client on every seated root; for `send` it runs `ConvertGridInstantMessageToXMLRPC`
//! and `doIMSending` unoverridden against a loopback listener, so the bytes below
//! are compared against bytes the pin's own serializer wrote and not against a
//! description of them; and for `offline` it runs the pin's third arm through
//! `HandleUndeliverableMessage` with `OfflineIMRegionModule` subscribed to it and
//! a loopback store standing in for the grid's. This file recomputes all seven
//! from the port and compares, so the stances are held to one standard and the
//! recorded ones are a check on the modelled ones rather than a restatement of
//! them.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{self, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use base64::Engine;
use ferroan_config::Config;
use ferroan_llsd::xml;
use ferroan_region::grid_arms::{ANSWERS, INVITATIONS};
use ferroan_region::grid_send::request_body;
use ferroan_region::instant_message::{
    Bound, Delivery, GridInstantMessage, InboundFields, InboundStop, Incoming, MessageTransfer,
    RemoteCaller, SceneAgent, SendReport, caller_address, on_incoming, xmlrpc_fields,
};
use ferroan_region::instant_message_door::finds_a_client;
use ferroan_region::offer_drive::{Plan, Target, plan_grid_offer};
use ferroan_region::offline_message::{
    DIALOG_MESSAGE_FROM_AGENT, OFFLINE_MODULE, OfflineMessages, Store,
};
use ferroan_scene::instant_message::OutboundMessage;
use serde_json::Value;
use sha2::{Digest, Sha256};
use uuid::Uuid;

/// The clock [`on_incoming`] reads. The recorded line names the branch 162-163
/// took and not the second it took it in, so the value is only ever a witness
/// that the branch ran.
const CLOCK: u32 = 1_700_000_000;

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("../../fixtures/instant-message/{name}"))
}

fn uuid_str(text: &str) -> Uuid {
    Uuid::parse_str(text).unwrap_or_else(|_| panic!("uuid {text}"))
}

fn scenes_of(value: &Value) -> Vec<Vec<SceneAgent>> {
    value
        .as_array()
        .map(|scenes| {
            scenes
                .iter()
                .map(|scene| {
                    scene
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|agent| SceneAgent {
                            agent: uuid_str(agent["agent"].as_str().unwrap()),
                            child: agent["child"].as_bool().unwrap(),
                            deleted: agent["deleted"].as_bool().unwrap(),
                        })
                        .collect()
                })
                .collect()
        })
        .unwrap_or_default()
}

fn pages_of(value: &Value) -> Vec<Vec<Uuid>> {
    value
        .as_array()
        .map(|pages| {
            pages
                .iter()
                .map(|page| {
                    page.as_array()
                        .unwrap()
                        .iter()
                        .map(|id| uuid_str(id.as_str().unwrap()))
                        .collect()
                })
                .collect()
        })
        .unwrap_or_default()
}

fn set_of(value: &Value) -> BTreeSet<Uuid> {
    value
        .as_array()
        .map(|ids| {
            ids.iter()
                .map(|id| uuid_str(id.as_str().unwrap()))
                .collect()
        })
        .unwrap_or_default()
}

fn cache_of(value: &Value) -> BTreeMap<Uuid, Uuid> {
    value
        .as_object()
        .map(|map| {
            map.iter()
                .map(|(key, region)| (uuid_str(key), uuid_str(region.as_str().unwrap())))
                .collect()
        })
        .unwrap_or_default()
}

fn transfer_of(case: &Value) -> MessageTransfer {
    let trusted = case["trusted"]
        .as_array()
        .map(|rows| {
            rows.iter()
                .filter_map(|row| caller_address(row.as_str().unwrap()))
                .collect()
        })
        .unwrap_or_default();
    MessageTransfer {
        message_key: case["message_key"].as_str().unwrap_or("").to_owned(),
        to_root_only: case["to_root_only"].as_bool().unwrap_or(false),
        undelivered_handler: case["handler"].as_bool().unwrap_or(false),
        scenes: scenes_of(&case["scenes"]),
        presence_pages: pages_of(&case["presence_pages"]),
        regions: set_of(&case["regions"]),
        send_ok: set_of(&case["send_ok"]),
        cache: cache_of(&case["cache"]),
        trusted,
    }
}

fn wire_message(case: &Value) -> GridInstantMessage {
    let mut im = GridInstantMessage::new(
        uuid_str(case["from"].as_str().unwrap()),
        uuid_str(case["to"].as_str().unwrap()),
    );
    im.from_agent_name = case["name"].as_str().unwrap().to_owned();
    im.dialog = u8::try_from(case["dialog"].as_u64().unwrap()).unwrap();
    im.from_group = case["from_group"].as_bool().unwrap();
    im.message = case["message"].as_str().unwrap().to_owned();
    im.im_session_id = uuid_str(case["session"].as_str().unwrap());
    im.offline = u8::try_from(case["offline"].as_u64().unwrap()).unwrap();
    im.parent_estate_id = u32::try_from(case["estate"].as_u64().unwrap()).unwrap();
    im.region_id = uuid_str(case["region"].as_str().unwrap());
    im.timestamp = u32::try_from(case["timestamp"].as_u64().unwrap()).unwrap();
    im.binary_bucket = case["bucket"]
        .as_array()
        .unwrap()
        .iter()
        .map(|byte| u8::try_from(byte.as_u64().unwrap()).unwrap())
        .collect();
    if let Some(bits) = case["position_bits"].as_array() {
        im.position = [0, 1, 2]
            .map(|index| f32::from_bits(u32::try_from(bits[index].as_u64().unwrap()).unwrap()));
    } else {
        let position = case["position"].as_array().unwrap();
        im.position = [0, 1, 2].map(|index| position[index].as_f64().unwrap() as f32);
    }
    im
}

fn route_message(case: &Value) -> GridInstantMessage {
    let mut im = GridInstantMessage::new(Uuid::nil(), uuid_str(case["to"].as_str().unwrap()));
    im.from_agent_name = "A".to_owned();
    im.message = "m".to_owned();
    im.dialog = u8::try_from(case["dialog"].as_u64().unwrap_or(19)).unwrap();
    im
}

fn field_string(fields: &Value, name: &str) -> Option<String> {
    match fields.get(name) {
        None | Some(Value::Null) => None,
        Some(value) => Some(value.as_str().unwrap().to_owned()),
    }
}

fn inbound_of(case: &Value) -> InboundFields {
    let fields = &case["fields"];
    InboundFields {
        from_agent_id: field_string(fields, "from_agent_id"),
        to_agent_id: field_string(fields, "to_agent_id"),
        im_session_id: field_string(fields, "im_session_id"),
        timestamp: field_string(fields, "timestamp"),
        from_agent_name: field_string(fields, "from_agent_name"),
        message: field_string(fields, "message"),
        message_is_null: matches!(fields.get("message"), Some(Value::Null)),
        dialog: field_string(fields, "dialog"),
        from_group: field_string(fields, "from_group"),
        offline: field_string(fields, "offline"),
        parent_estate_id: field_string(fields, "parent_estate_id"),
        position_x: field_string(fields, "position_x"),
        position_y: field_string(fields, "position_y"),
        position_z: field_string(fields, "position_z"),
        region_id: field_string(fields, "region_id"),
        binary_bucket: field_string(fields, "binary_bucket"),
        message_key: field_string(fields, "message_key"),
    }
}

fn caller_of(case: &Value) -> Option<RemoteCaller> {
    let caller = case.get("caller")?;
    if caller.is_null() {
        return None;
    }
    Some(RemoteCaller {
        address: caller["address"].as_str().unwrap().to_owned(),
        script: caller["script"].as_bool().unwrap(),
    })
}

fn dash_uuid(value: Option<Uuid>) -> String {
    value
        .map(|id| id.to_string())
        .unwrap_or_else(|| "-".to_owned())
}

fn delivery_word(delivery: Delivery) -> &'static str {
    match delivery {
        Delivery::None => "none",
        Delivery::Root => "root",
        Delivery::Child => "child",
        Delivery::Grid => "grid",
        Delivery::Unhandled => "unhandled",
    }
}

fn result_word(result: Option<bool>) -> &'static str {
    match result {
        None => "none",
        Some(true) => "true",
        Some(false) => "false",
    }
}

fn yes_no(value: bool) -> &'static str {
    if value { "yes" } else { "no" }
}

fn join_ids(ids: &[Uuid]) -> String {
    if ids.is_empty() {
        "-".to_owned()
    } else {
        ids.iter()
            .map(|id| id.to_string())
            .collect::<Vec<_>>()
            .join(",")
    }
}

fn join_scenes(scenes: &[usize]) -> String {
    if scenes.is_empty() {
        "-".to_owned()
    } else {
        scenes
            .iter()
            .map(|scene| scene.to_string())
            .collect::<Vec<_>>()
            .join(",")
    }
}

fn scene_word(scene: Option<usize>) -> String {
    scene
        .map(|index| index.to_string())
        .unwrap_or_else(|| "-".to_owned())
}

fn wire_line(case: &Value) -> String {
    let im = wire_message(case);
    let key = case["message_key"].as_str().unwrap();
    let fields = xmlrpc_fields(&im, key).unwrap();
    let shown_key = fields.message_key.as_deref().unwrap_or("-");
    let bucket = if fields.binary_bucket.is_empty() {
        "-"
    } else {
        fields.binary_bucket.as_str()
    };
    format!(
        "WIRE {id} from={from} to={to} session={session} im={im} timestamp={timestamp} estate={estate} dialog={dialog} offline={offline} group={group} pos={x},{y},{z} region={region} bucket={bucket} key={shown_key} handle={handle} name={name} message={message}",
        id = case["id"].as_str().unwrap(),
        from = fields.from_agent_id,
        to = fields.to_agent_id,
        session = fields.from_agent_session,
        im = fields.im_session_id,
        timestamp = fields.timestamp,
        estate = fields.parent_estate_id,
        dialog = fields.dialog,
        offline = fields.offline,
        group = fields.from_group,
        x = fields.position_x,
        y = fields.position_y,
        z = fields.position_z,
        region = fields.region_id,
        handle = fields.region_handle,
        name = fields.from_agent_name,
        message = fields.message,
    )
}

fn route_line(case: &Value) -> String {
    let mut transfer = transfer_of(case);
    let im = route_message(case);
    let report = transfer
        .send(&im, case["muted"].as_bool().unwrap_or(false))
        .unwrap();
    route_from(case["id"].as_str().unwrap(), &report)
}

fn route_from(id: &str, report: &SendReport) -> String {
    format!(
        "ROUTE {id} delivery={} scene={} result={} undelivered={} cache={} tried={} no_scene={}",
        delivery_word(report.delivery),
        scene_word(report.scene),
        result_word(report.result),
        yes_no(report.undelivered),
        dash_uuid(report.cache_region),
        join_ids(&report.tried),
        yes_no(report.no_scene),
    )
}

/// One `send` case, read back from the port's own encoder.
///
/// [`request_body`] is the whole of the outbound message's serialization, so this
/// is the same measurement the recorder makes: the recorder parses the bytes the
/// pin's `XmlRpcRequest` put on the wire, and this parses the bytes
/// [`request_body`] returns. Both are read into `(member, type, text)` triples and
/// compared as a set, because the one thing the two cannot agree on is the order.
fn send_line(case: &Value) -> String {
    let message = wire_message(case);
    let key = case["message_key"].as_str().unwrap();
    let body = request_body(&message, key).unwrap();
    let sent = read_sent(&body);
    format!(
        "SEND {id} method={method} bytes={bytes} table={table}",
        id = case["id"].as_str().unwrap(),
        method = sent.method,
        bytes = body.len(),
        table = table_of(&sent),
    )
}

/// What the pin wrote, read back: the method name and every member of the one
/// struct the call carries, sorted by member name.
///
/// The type is the element's own name as it came off the wire and not a CLR type
/// name, because the element name is the thing being compared. `XmlValue::Int`
/// answers `System.Int32`, and a table of CLR names would agree with a serializer
/// that wrote `<int>` where the pin wrote `<i4>` and so would never tell anyone
/// that the two disagree.
fn read_sent(body: &[u8]) -> Sent {
    let root =
        xml::parse(body).unwrap_or_else(|error| panic!("the request body is not XML: {error}"));
    let method = root
        .child("methodName")
        .map_or_else(String::new, |element| element.text());
    let call = root.child("params").unwrap().child("param").unwrap();
    let members = call.child("value").unwrap().child("struct").unwrap();
    let mut out = Vec::new();
    for member in members.elements() {
        let name = member.child("name").unwrap().text();
        let typed = member
            .child("value")
            .unwrap()
            .elements()
            .next()
            .unwrap_or_else(|| panic!("member {name} carries no typed value"));
        out.push((name, typed.name.clone(), typed.text()));
    }
    // Sorted, and not left in the order the bytes carry it. .NET randomizes string
    // hashes per process, so the pin's `Hashtable` enumeration order — and with it
    // the order `XmlRpcRequest` writes the members in — differs from one run of
    // the recorder to the next. A table that kept the wire order would be a
    // different hash on every regeneration and a fixture that passed by luck on
    // the run that happened to agree with the port.
    out.sort_by(|left, right| left.0.cmp(&right.0));
    Sent {
        method,
        members: out,
    }
}

/// The method name and the sorted member table of one request body.
struct Sent {
    method: String,
    members: Vec<(String, String, String)>,
}

/// The canonical table's one escape, spelled the way `Esc` in
/// `tools/instant-message-oracle/Program.cs` spells it. A member's text is
/// whatever the message carried, so it can hold the separator, the field
/// separator, a backslash or a line break, and the table has to be readable by a
/// person and reproducible by a program. The two sides have to agree exactly or
/// the digest cannot match.
fn esc(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            ';' => out.push_str("\\s"),
            '/' => out.push_str("\\p"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            _ => out.push(c),
        }
    }
    out
}

fn table_of(sent: &Sent) -> String {
    sent.members
        .iter()
        .map(|(name, kind, text)| format!("{}/{}/{}", esc(name), esc(kind), esc(text)))
        .collect::<Vec<_>>()
        .join(";")
}

/// One body with its `<member>` elements put into name order, and nothing else
/// touched.
///
/// This is the measurement behind the claim the fixture makes about the two
/// serializers: the pin's bytes and [`request_body`]'s are the same bytes in the
/// same spelling except for the order of the members, and the members' order is
/// the one thing .NET will not hold still. Sorting both sides' member blocks is
/// what makes that comparable without pretending the pin's order is
/// reproducible. Splitting on the two tags is exact here because a `<member>`
/// block cannot contain a nested one and no `<` survives into a body unescaped.
fn ordered_members(body: &[u8]) -> String {
    let text = std::str::from_utf8(body).unwrap();
    let open = text.find("<struct>").unwrap() + "<struct>".len();
    let close = text.rfind("</struct>").unwrap();
    let mut members = Vec::new();
    let mut rest = &text[open..close];
    while let Some(start) = rest.find("<member>") {
        let end = rest.find("</member>").unwrap() + "</member>".len();
        members.push(&rest[start..end]);
        rest = &rest[end..];
    }
    members.sort();
    let mut out = String::with_capacity(text.len());
    out.push_str(&text[..open]);
    for member in &members {
        out.push_str(member);
    }
    out.push_str(&text[close..]);
    out
}

/// What `InstantMessageModule` did to the message, and only when the loop raised.
///
/// `EventManager.cs` 2125-2144 invokes the subscription once per raise, so a case
/// the loop at `MessageTransferModule.cs` 402-411 raised on nowhere never reaches
/// `OnInstantMessage`, and neither the switch at 146-156 nor the clock at 162-163
/// touches it. Calling [`on_incoming`] anyway would stamp a message nobody raised
/// on and report the stamp as a delivery.
fn subscription(raised: bool, message: &mut GridInstantMessage) -> Incoming {
    let mut incoming = Incoming {
        passed: false,
        offline: message.offline,
        timestamp: message.timestamp,
        stamped: false,
    };
    if raised {
        incoming = on_incoming(message, CLOCK);
    }
    incoming
}

/// One inbound case, read back from the port. The recorder wrote this line from
/// the pin's own assemblies, so the two have to agree field for field.
///
/// `stop` and `delivery` are not in the recorded line, and the port still computes
/// both. The pin's observable answer to a refusal is `success=FALSE` with nothing
/// raised, whatever the refusal was, so a stop vocabulary would be the harness's
/// opinion rather than a record: `in-missing`, `in-key`, `in-script`, `in-250`,
/// `in-bad` and `in-empty-scenes` answer the same line. `raise` and `unhandled`
/// are what the pin did instead, and the distinctions the handler's security
/// rests on survive them, because they change the answer: a trusted caller of
/// dialog 25 raises and a script's or an untrusted one does not.
///
/// Every field after `scenes` is `-` when nothing was parsed. A refusal before
/// 379-400 leaves no `GridInstantMessage` at all and the exception paths lose the
/// one that was built, so a zero there would be a value nobody parsed.
fn inbound_line(case: &Value) -> String {
    let transfer = transfer_of(case);
    let (report, mut message) = transfer
        .accept_message(&inbound_of(case), caller_of(case).as_ref())
        .unwrap();
    let incoming = subscription(report.raises() > 0, &mut message);
    let parsed = report.stop == InboundStop::Done;
    let shown = |value: String| if parsed { value } else { "-".to_owned() };
    format!(
        "IN {id} success={} raise={} unhandled={} scenes={} pos={},{},{} dialog={} offline={} timestamp={} estate={} group={} from={} to={} message={} bucket={}",
        if report.success { "TRUE" } else { "FALSE" },
        report.raises(),
        if report.delivery == Delivery::Unhandled {
            1
        } else {
            0
        },
        join_scenes(&report.scenes),
        shown(report.position[0].clone()),
        shown(report.position[1].clone()),
        shown(report.position[2].clone()),
        shown(report.dialog.to_string()),
        shown(report.offline.to_string()),
        if parsed && incoming.stamped {
            "filled".to_owned()
        } else {
            shown(incoming.timestamp.to_string())
        },
        shown(report.parent_estate_id.to_string()),
        if !parsed {
            "-".to_owned()
        } else if report.from_group {
            "TRUE".to_owned()
        } else {
            "FALSE".to_owned()
        },
        shown(report.from_agent_id.to_string()),
        shown(report.to_agent_id.to_string()),
        shown(report.message.len().to_string()),
        shown(report.bucket_len.to_string()),
        id = case["id"].as_str().unwrap(),
    )
}

/// Whether one of the three subscriptions the pin holds at the point the loop
/// raises would have taken `dialog`.
///
/// The first is [`on_incoming`]'s switch, and the other two are the dialog sets
/// [`ANSWERS`] and [`INVITATIONS`] name, each of which is the set its own
/// `OnGridInstantMessage` returns on. The three are disjoint, so no order of
/// asking them changes the answer and the pin's event carries no order to
/// observe.
///
/// The fourth arm, `grid_arms::OFFERS`, is deliberately not here. It takes the
/// two offers and then hands them to a worker, so whether the recipient hears
/// anything is what the read answered and not the claim; `offer_line` records
/// that, and `filter` on an offer is what the order it built left. No `deliver`
/// case carries dialog 4 or 9, so the omission moves no line.
fn takes(incoming: &Incoming, dialog: u8) -> bool {
    incoming.passed || ANSWERS.contains(&dialog) || INVITATIONS.contains(&dialog)
}

/// One deliver case, read back from the port.
///
/// `filter` means something different on the two sides of this comparison, and
/// the fixture is where the difference is settled. The recorder sets it from a
/// recording `IClientAPI` that `MessageTransferModule.SendInstantMessage` 168 or
/// 177 handed the packet to, so it witnesses the whole local delivery chain. The
/// port does not deliver, so [`takes`] sets it from the subscriptions and the
/// loop's raise count, which are the chain's first two links. On every recorded
/// case the two agree, and that agreement is the claim; a mute, or a presence
/// the chain cannot reach, would read `none` on both sides for a reason the port
/// does not model.
///
/// An offer — dialog 4 or 9 — is not a `deliver` case and has its own kind,
/// because its line carries a read, an update and an order and this one carries
/// none of the three. What stays here is the seven dialogs the two subscriptions
/// post, and one behaviour of the pin that is still no case: a `[Messaging]`
/// module gate moves `filter` and nothing else, and answering one here would mean
/// restating a rule that lives in the region's `config.rs` and that its own tests
/// already drive. `docs/found/Q907.md` names it and the rows the unbuilt
/// subscribers belong to.
///
/// `unhandled` counts the event 412-422 raises, which the pin raises only when
/// nothing raised, so it and `raise` cannot both be non-zero on one line.
fn deliver_line(case: &Value) -> String {
    let transfer = transfer_of(case);
    let (report, mut message) = transfer
        .accept_message(&inbound_of(case), caller_of(case).as_ref())
        .unwrap();
    let raised = report.raises() > 0;
    let incoming = subscription(raised, &mut message);
    let parsed = report.stop == InboundStop::Done;
    let stamp = if !parsed {
        "-".to_owned()
    } else if incoming.stamped {
        "filled".to_owned()
    } else {
        incoming.timestamp.to_string()
    };
    let shown = |value: String| if parsed { value } else { "-".to_owned() };
    format!(
        "DEL {id} success={} raise={} unhandled={} filter={} dialog={} offline={} stamp={} to={}",
        if report.success { "TRUE" } else { "FALSE" },
        report.raises(),
        if report.delivery == Delivery::Unhandled {
            1
        } else {
            0
        },
        if raised && takes(&incoming, report.dialog) {
            "pass"
        } else {
            "none"
        },
        shown(report.dialog.to_string()),
        shown(report.offline.to_string()),
        stamp,
        shown(report.to_agent_id.to_string()),
        id = case["id"].as_str().unwrap(),
    )
}

/// The reply a case's store answers, and the status it answers it with. The
/// default is the one the pinned service answers for a message it saved:
/// `OfflineIMServiceRobustConnector` writes `True`, and a connector that reads
/// `ParseXmlResponse` never sees a null (`ServerUtils.cs` 509-526 answers an empty
/// or undecodable reply with an empty dictionary).
fn reply_of(case: &Value) -> String {
    match case.get("reply") {
        Some(Value::String(text)) => text.clone(),
        _ => {
            "<?xml version=\"1.0\"?>\n<ServerResponse>\n  <RESULT>True</RESULT>\n</ServerResponse>"
                .to_owned()
        }
    }
}

fn status_of(case: &Value) -> u16 {
    case["status"].as_u64().unwrap_or(200) as u16
}

/// A loopback store: records every request body it is sent and answers each with
/// the reply the case injects.
///
/// The shape is the recorder's `StoreProbe` and for the same reason — the pin's
/// `MakeRequest` 162-176 is synchronous and blocks its caller, so the store has to
/// be listening on another thread. The port is found by binding `:0`, a race no
/// fixture closes and one neither run can lose: nothing else here is told to take a
/// port, and a collision would surface as a refused connection the case's own
/// `posted=0` would then read as a gate rather than as a harness fault.
struct StoreProbe {
    url: String,
    log: Arc<Mutex<Log>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

/// What this probe has taken: the requests it accepted and the body of the last
/// one it could read.
///
/// Both go up in the one critical section and never apart, as
/// `tests/offline_message.rs`'s log does (Q964): a reader that waits for one
/// witness and reads the other must not be able to see one and not the other, in
/// either direction. A count that can be read without the body beside it is a
/// count a reader can be ahead of.
struct Log {
    posts: usize,
    body: Option<String>,
}

impl StoreProbe {
    fn new(reply: String, status: u16) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        // Non-blocking, because `TcpListener` carries no read timeout and a plain
        // `accept` would park the thread past `dispose`, which joins. The poll
        // interval is short enough that the wait a case does not use costs nothing
        // and the one it does is not visible.
        listener.set_nonblocking(true).unwrap();
        let log = Arc::new(Mutex::new(Log {
            posts: 0,
            body: None,
        }));
        let stop = Arc::new(AtomicBool::new(false));
        let (taken, halted) = (Arc::clone(&log), Arc::clone(&stop));
        let thread = std::thread::spawn(move || {
            while !halted.load(Ordering::SeqCst) {
                let Ok((mut stream, _)) = listener.accept() else {
                    std::thread::sleep(Duration::from_millis(2));
                    continue;
                };
                // `accept` hands over a socket carrying the listener's own status
                // flags, so the request would be read non-blocking and the reply
                // written half. Back to blocking, and a read timeout so a client
                // that connects and says nothing cannot hold `dispose`, which joins.
                stream.set_nonblocking(false).unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(5)))
                    .unwrap();
                // The read runs outside the lock: it waits on a socket for up to
                // the five seconds above, and the log is held for an assignment
                // and an increment.
                let text = read_post_body(&mut stream);
                // The body and the count that stands for it go up in the one
                // critical section, and not one after the other, as
                // `tests/offline_message.rs`'s probe does (Q964): a reader that
                // waits for one witness and reads the other must not be able to
                // see one and not the other.
                let mut log = taken.lock().unwrap();
                if let Some(text) = text {
                    log.body = Some(text);
                }
                // A connection whose body could not be read is still a request
                // this store took, and the count has always counted it.
                log.posts += 1;
                drop(log);
                let _ = write_reply(&mut stream, status, &reply);
            }
        });
        Self {
            url,
            log,
            stop,
            thread: Some(thread),
        }
    }

    /// The `[Messaging]` section the pin's `Initialise` 50-81 reads and the one
    /// [`OfflineMessages::from_config`] reads off the same three keys: the module
    /// name, the URL this probe answers on, and the group gate, which a case writes
    /// only when it wants the gate shut.
    fn settings(&self, case: &Value) -> String {
        let mut text = format!(
            "[Messaging]\nOfflineMessageModule={module}\nOfflineMessageURL={url}\n",
            module = case["module"].as_str().unwrap_or(OFFLINE_MODULE),
            url = self.url,
        );
        if let Some(forward) = case["forward_group"].as_bool() {
            text.push_str(&format!("ForwardOfflineGroupMessages={forward}\n"));
        }
        text
    }

    fn posts(&self) -> usize {
        self.log.lock().unwrap().posts
    }

    fn body(&self) -> String {
        self.log
            .lock()
            .unwrap()
            .body
            .clone()
            .unwrap_or_else(|| "-".to_owned())
    }

    fn dispose(self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(thread) = self.thread {
            thread.join().unwrap();
        }
    }
}

/// The store's request body, read by its own `Content-Length` and not by the
/// close. The header block is capped because a client that never ends it would
/// otherwise grow it without bound. Named for what it reads and not for the port's
/// [`request_body`], which writes the other end of the same comparison.
fn read_post_body(stream: &mut TcpStream) -> Option<String> {
    let mut reader = BufReader::new(stream.try_clone().ok()?);
    let mut head = Vec::new();
    let mut byte = [0u8; 1];
    while head.len() < 64 * 1024 && reader.read(&mut byte).ok()? == 1 {
        head.push(byte[0]);
        if head.ends_with(b"\r\n\r\n") {
            break;
        }
    }
    let text = String::from_utf8(head).ok()?;
    let mut length = 0usize;
    for line in text.lines() {
        // The status line carries no colon, and a header block is read for the
        // one header this needs rather than required to be all headers.
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        if name.eq_ignore_ascii_case("content-length") {
            length = value.trim().parse().unwrap_or(0);
        }
    }
    // Bounded before it is kept, as every outside size here is: the store is a
    // loopback peer in a test, and a declared length past the cap is refused
    // rather than buffered.
    let length = length.min(1024 * 1024);
    let mut body = vec![0u8; length];
    reader.read_exact(&mut body).ok()?;
    String::from_utf8(body).ok()
}

fn write_reply(stream: &mut TcpStream, status: u16, reply: &str) -> io::Result<()> {
    let reason = match status {
        200 => "OK",
        500 => "Internal Server Error",
        _ => "Status",
    };
    stream.write_all(
        format!(
            "HTTP/1.1 {status} {reason}\r\nContent-Type: text/xml\r\n\
             Content-Length: {length}\r\nConnection: close\r\n\r\n",
            length = reply.len(),
        )
        .as_bytes(),
    )?;
    stream.write_all(reply.as_bytes())?;
    stream.flush()
}

/// The message the arm is handed, from the case's own thirteen fields. The one
/// byte fields arrive base64 the way the wire carries them and the `deliver` cases
/// beside them already are, and the three axes arrive as the strings the pin's
/// `Vector3` holds.
fn outbound_of(case: &Value) -> OutboundMessage {
    let fields = &case["fields"];
    let text = |name: &str| fields[name].as_str().unwrap().to_owned();
    OutboundMessage {
        from_agent_id: uuid_str(&text("from_agent_id")),
        from_agent_name: text("from_agent_name"),
        to_agent_id: uuid_str(&text("to_agent_id")),
        dialog: first_byte(&text("dialog")),
        from_group: text("from_group") == "TRUE",
        message: text("message"),
        im_session_id: uuid_str(&text("im_session_id")),
        offline: first_byte(&text("offline")),
        position: [
            text("position_x").parse().unwrap(),
            text("position_y").parse().unwrap(),
            text("position_z").parse().unwrap(),
        ],
        binary_bucket: base64::engine::general_purpose::STANDARD
            .decode(text("binary_bucket"))
            .unwrap(),
        parent_estate_id: text("parent_estate_id").parse().unwrap(),
        region_id: uuid_str(&text("region_id")),
        timestamp: text("timestamp").parse().unwrap(),
    }
}

fn first_byte(text: &str) -> u8 {
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(text)
        .unwrap_or_else(|error| panic!("the case's byte field is not base64: {error}"));
    *bytes.first().unwrap_or(&0)
}

/// Whether `FindClient` 158-167 would have found the sender: a presence in the
/// module's scenes holding their id and not a child's. The seat list is the case's
/// own, and the rule is [`finds_a_client`]'s and is not restated here — the
/// delivery thread calls the same function over the one seat row a frame answers,
/// so the two cannot drift, and a case that seated the sender as a child reads the
/// same refusal the port gives it.
///
/// What is not run here is the *walk*, because a running frame per case is a
/// frame this kind does not need. `tests/offline_message.rs` is the test that puts
/// a real sender on a real region, and its module doc records under "What this
/// test cannot witness" why the notice's arrival cannot be read off one: the
/// region's only dialog-0 producer is the bot door, and an NPC it created holds no
/// viewer feed. What this line records is what the store was sent and what the
/// sender was told, and the seat decides only whether the second happened at all.
fn seated(scenes: &Value, sender: Uuid) -> bool {
    finds_a_client(
        scenes_of(scenes)
            .iter()
            .flatten()
            .map(|agent: &SceneAgent| (agent.agent, agent.child)),
        sender,
    )
}

/// One offline case, read back from the port.
///
/// The three tokens are the ones both sides can reproduce and no others. `posted`
/// is the count of requests the store actually received, `body` is the bytes it
/// actually received, and `notice` is the message the port actually built for the
/// sender. What the recorder does *not* put on the line is the HTTP method, the
/// path, the status and the callback answer at 196-199: the method and the path are
/// the connector's own constants and a replay could only restate them, and the
/// answer is derived from the dialog, which the body already carries.
///
/// `stamp=clock` is the one token neither side reproduces. `GridInstantMessage.cs`
/// 101-102 stamps the clock and the recorded line names the branch rather than the
/// second, exactly as the `deliver` kind's `stamp` does.
fn offline_line(case: &Value) -> String {
    let probe = StoreProbe::new(reply_of(case), status_of(case));
    // A multi-thread runtime, because `store` runs the request through a held
    // handle from this thread and a current-thread one cannot be driven from
    // outside the thread that built it. One worker is enough: the call is one
    // request and the store is on another thread entirely.
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .unwrap();
    let config = Config::parse(&probe.settings(case)).unwrap();
    let message = outbound_of(case);
    let answer = OfflineMessages::from_config(&config, runtime.handle().clone()).unwrap();
    let notice = match &answer {
        // 55-56 and 95-96: the module is off, so nothing subscribed and the pin's
        // `HandleUndeliverableMessage` 204 answers `result(false)` without a post.
        None => "none".to_owned(),
        Some(offline) => match offline.store(&message) {
            Store::Skipped | Store::Failed => "none".to_owned(),
            Store::Answered { success, reason } => {
                if message.dialog != DIALOG_MESSAGE_FROM_AGENT
                    || !seated(&case["scenes"], message.from_agent_id)
                {
                    "none".to_owned()
                } else {
                    notice_line(&offline.notice(&message, success, &reason))
                }
            }
        },
    };
    let line = format!(
        "OFF {id} posted={posted} body={body} notice={notice}",
        id = case["id"].as_str().unwrap(),
        posted = probe.posts(),
        body = probe.body(),
    );
    drop(runtime);
    probe.dispose();
    line
}

/// The notice's fields, in the order the recorder writes them. Every one is the
/// pin's: the two ids the swap at 234-235 reverses, `"System"` at 235, dialog 0,
/// `offline` 0 from 239's `false`, the zero position, the empty bucket from 110's
/// `Array.Empty<byte>()`, and the estate and region a null scene leaves at their
/// field defaults (95-99 does not run).
fn notice_line(notice: &OutboundMessage) -> String {
    let bucket = base64::engine::general_purpose::STANDARD.encode(&notice.binary_bucket);
    format!(
        "from={from} to={to} session={session} name={name} dialog={dialog} group={group} \
         offline={offline} estate={estate} region={region} pos={x},{y},{z} bucket={bucket} \
         message={message} stamp=clock",
        from = notice.from_agent_id,
        to = notice.to_agent_id,
        session = notice.im_session_id,
        name = notice.from_agent_name,
        dialog = notice.dialog,
        group = if notice.from_group { "TRUE" } else { "FALSE" },
        offline = notice.offline,
        estate = notice.parent_estate_id,
        region = notice.region_id,
        // The pin passes `new Vector3()` at 239, so all three are zero and the two
        // languages' float formatting cannot differ here. A case that gave the
        // notice a position of its own would have to compare them another way.
        x = notice.position[0],
        y = notice.position[1],
        z = notice.position[2],
        bucket = if notice.binary_bucket.is_empty() {
            "-".to_owned()
        } else {
            bucket
        },
        message = notice.message,
    )
}

/// One offer case, read back from the port.
///
/// An offer is not a delivery a subscription makes and `filter` can report on its
/// own. `InventoryTransferModule` 429-471 and 472-506 read the recipient's own
/// copy first, and what that read answers decides both whether the bulk update
/// goes and whether the message goes at all: 447-448 and 459-460 return before
/// 469 for `InventoryOffered`, while 485-486 and 493-495 skip the update and fall
/// through to 504 for `TaskInventoryOffered`. So the line carries the read and its
/// answer, the count of bulk updates and the order the client saw them in, and
/// `filter` is what that order leaves rather than a subscription's opinion.
///
/// The decision is the port's own [`plan_grid_offer`] and not a second copy of it:
/// it returns at 431, 436 and 474 before any service call, names the node 445,
/// 457, 483 or 491 reads, and carries the bucket 465-467 or 499-502 leaves the
/// message holding. What it cannot know is whether the recipient had a copy, so
/// the case says. An `inventory` block names the row the fixture's inventory
/// service answers and its absence answers nothing, which is the same null the
/// pin's four branches turn on. The block is a sibling of `fields` and not a
/// member of it, because `MessageTransferModule` 241-251 copies every member of
/// the hashtable into the message and a nested object there is not a field the
/// pin could have read.
///
/// `bucket` is the length the message carries once the case has run. For both
/// dialogs that is the length the pin sent, because 465-467 and 499-502 mutate
/// `im.binaryBucket` in place before 469 and 504; for every return path it is the
/// length the wire carried, because nothing rewrote it. The one byte 499-502 cuts
/// a seventeen-byte bucket to is the reason `off-task-folder` and `off-folder`
/// carry the same seventeen bytes and record seventeen and one.
///
/// A case the raise loop never raised on is not one the arm sees either: 412-422
/// raises the unhandled event and 424's switch is never reached, so the plan is
/// `NotMine`, nothing is read and nothing is sent, while `dialog` and the rest of
/// the line still describe the message the handler parsed.
fn offer_line(case: &Value) -> String {
    let transfer = transfer_of(case);
    let (report, mut message) = transfer
        .accept_message(&inbound_of(case), caller_of(case).as_ref())
        .unwrap();
    let raised = report.raises() > 0;
    let incoming = subscription(raised, &mut message);
    let parsed = report.stop == InboundStop::Done;
    let stamp = if !parsed {
        "-".to_owned()
    } else if incoming.stamped {
        "filled".to_owned()
    } else {
        incoming.timestamp.to_string()
    };
    let shown = |value: String| if parsed { value } else { "-".to_owned() };

    let plan = if parsed && raised {
        plan_grid_offer(report.dialog, &message.binary_bucket, message.im_session_id)
    } else {
        Plan::NotMine
    };
    let copied = case
        .get("inventory")
        .and_then(|inventory| inventory.get("node"))
        .and_then(Value::as_str)
        .is_some_and(|node| !node.is_empty());
    let (read, posted, updates, bucket) = match &plan {
        Plan::NotMine | Plan::Return => ("-".to_owned(), false, 0, message.binary_bucket.len()),
        Plan::Read {
            target,
            bucket: delivered,
            posts_without_a_copy,
        } => {
            let posted = copied || *posts_without_a_copy;
            (
                match target {
                    Target::Folder(_) => "folder".to_owned(),
                    Target::Item(_) => "item".to_owned(),
                },
                posted,
                usize::from(copied),
                if posted {
                    delivered.len()
                } else {
                    message.binary_bucket.len()
                },
            )
        }
    };
    let order = if !posted {
        "none".to_owned()
    } else if updates > 0 {
        "update,message".to_owned()
    } else {
        "message".to_owned()
    };
    let copy = if read == "-" {
        "-".to_owned()
    } else if copied {
        "yes".to_owned()
    } else {
        "no".to_owned()
    };
    format!(
        "OFF {id} success={} raise={} unhandled={} filter={} dialog={} offline={} stamp={} to={} read={} copy={} updates={} order={} bucket={}",
        if report.success { "TRUE" } else { "FALSE" },
        report.raises(),
        if report.delivery == Delivery::Unhandled {
            1
        } else {
            0
        },
        if posted { "pass" } else { "none" },
        shown(report.dialog.to_string()),
        shown(report.offline.to_string()),
        stamp,
        shown(report.to_agent_id.to_string()),
        read,
        copy,
        updates,
        order,
        shown(bucket.to_string()),
        id = case["id"].as_str().unwrap(),
    )
}

fn line_of(case: &Value) -> String {
    match case["kind"].as_str().unwrap() {
        "wire" => wire_line(case),
        "route" => route_line(case),
        "send" => send_line(case),
        "inbound" => inbound_line(case),
        "deliver" => deliver_line(case),
        "offline" => offline_line(case),
        "offer" => offer_line(case),
        other => panic!("kind {other}"),
    }
}

#[test]
fn instant_messages_match_dotnet_digest_and_literals() {
    let cases: Vec<Value> =
        serde_json::from_str(&fs::read_to_string(fixture("cases.json")).unwrap()).unwrap();
    let digest_file: Value =
        serde_json::from_str(&fs::read_to_string(fixture("digest.json")).unwrap()).unwrap();
    assert_eq!(digest_file["runtime"], "10.0.14");
    // The revision the recorder builds and runs, which `docs/REFERENCES.md`'s main
    // row reserves for everything but the Jolt oracles. The four files the port
    // names in its notice are byte-identical at the older pin too, and the three
    // that differ are off the message path; `fixtures/instant-message/README.md`
    // records the comparison.
    assert_eq!(
        digest_file["pin"],
        "7dbaf74dd6d4c520d31875b7e37a31fade29323a"
    );
    assert_eq!(digest_file["culture"], "en-US");
    // The dialog bytes the recorder reads off the pinned enum, in the order it
    // names them. The first seven are the ones the three filtering kinds depend on
    // — `OfflineIMRegionModule.UndeliveredMessage` 208-215's five, the V1 core
    // module's sixth (`OfflineMessageModule.cs` 228-233) and the teleport the
    // `deliver` cases carry — and the six after are Q907's: the four answers
    // `InventoryTransferModule` 507-512 posts unchanged and the two invitations
    // `LureModule` 203-213 forwards beyond that teleport. The fixture's own bytes
    // are base64 and the enum is declared in the OpenMetaverse assembly and not
    // anywhere in the pin's `Source/`, so a dialog number typed by hand into a case
    // or into this assertion would be a guess the digest could not check, and a
    // case naming the wrong byte for `GroupNotice` would record a `posted=0` that
    // reads like the pin refusing it.
    assert_eq!(digest_file["dialogs"], "19,0,32,3,4,9,25,5,6,10,11,22,26");
    assert_eq!(digest_file["cases"], cases.len());
    let mut canonical = String::new();
    for case in &cases {
        canonical.push_str(&line_of(case));
        canonical.push('\n');
    }
    let digest = format!("{:x}", Sha256::digest(canonical.as_bytes()));
    let expected = digest_file["digest"].as_str().unwrap();
    if digest != expected {
        if let Ok(path) = std::env::var("FERROAN_IM_CANONICAL") {
            fs::write(path, &canonical).unwrap();
        }
        panic!("digest {digest} != {expected}");
    }
    let literals: Value =
        serde_json::from_str(&fs::read_to_string(fixture("literals.json")).unwrap()).unwrap();
    let rows = literals["cases"].as_array().unwrap();
    assert!(rows.len() >= 40, "literal sample is too small");
    // Every kind the recorder knows must appear in the literal sample, so a kind
    // cannot be added to the cases without its bytes being recorded beside the
    // digest. The digest alone would pass on a kind whose line the sample never
    // shows, which is the half of this fixture a reader cannot check by eye.
    let kinds: BTreeSet<&str> = cases
        .iter()
        .map(|case| case["kind"].as_str().unwrap())
        .collect();
    assert_eq!(
        kinds,
        BTreeSet::from([
            "wire", "route", "send", "inbound", "deliver", "offline", "offer"
        ]),
        "the recorder's kinds changed"
    );
    for kind in &kinds {
        assert!(
            rows.iter().any(|row| cases
                .iter()
                .find(|case| case["id"].as_str() == Some(row["id"].as_str().unwrap()))
                .is_some_and(|case| case["kind"].as_str() == Some(*kind))),
            "no literal case records the {kind} kind"
        );
    }
    // The five kinds the recorder runs from the pin's assemblies carry every
    // case: their lines are the observations, so a reader comparing the port
    // against the pin has to be able to see all of them and not a selection.
    // `route` and `wire` are the transcribed ones and the sample carries eight
    // and two.
    for case in &cases {
        let kind = case["kind"].as_str().unwrap();
        if !matches!(kind, "inbound" | "deliver" | "send" | "offline" | "offer") {
            continue;
        }
        let id = case["id"].as_str().unwrap();
        assert!(
            rows.iter().any(|row| row["id"].as_str() == Some(id)),
            "{id} is {kind} and the literal sample does not carry it"
        );
    }
    for row in rows {
        let id = row["id"].as_str().unwrap();
        let case = cases
            .iter()
            .find(|case| case["id"].as_str() == Some(id))
            .unwrap_or_else(|| panic!("literal {id}"));
        assert_eq!(line_of(case), row["line"].as_str().unwrap(), "{id}");
    }
    // The `send` rows carry the request body the pin actually wrote, and that is
    // the evidence the canonical member table stands in for: the table says what
    // the seventeen members were, the body says what the pin's serializer made of
    // them — the declaration, the `<i4>` the one boxed `int` became, the
    // `<string />` an empty message became and the entities a `&`, `<` and `>`
    // became.
    //
    // The comparison is over the body with its `<member>` elements put into name
    // order, and not over the raw bytes, because the raw bytes are not
    // reproducible: `XmlRpcRequest` enumerates a `Hashtable`, .NET randomizes
    // string hashes per process, and two runs of the same recorder over the same
    // cases wrote the same seventeen members in two different orders. Everything
    // else about the two bodies is compared as written, so a difference in the
    // declaration, in an element name, in an escape or in a value still fails
    // here. The lengths are compared too, which the member comparison implies and
    // which names the difference when it trips.
    for row in rows {
        let id = row["id"].as_str().unwrap();
        let case = cases
            .iter()
            .find(|case| case["id"].as_str() == Some(id))
            .unwrap_or_else(|| panic!("literal {id}"));
        if case["kind"].as_str().unwrap() != "send" {
            continue;
        }
        let recorded = row["body"]
            .as_str()
            .unwrap_or_else(|| panic!("{id} is a send case and its row carries no body"))
            .as_bytes();
        let key = case["message_key"].as_str().unwrap();
        let mine = request_body(&wire_message(case), key).unwrap();
        assert_eq!(
            recorded.len(),
            mine.len(),
            "{id}: the pin wrote {} bytes and the port writes {}",
            recorded.len(),
            mine.len()
        );
        assert_eq!(
            ordered_members(recorded),
            ordered_members(&mine),
            "{id}: the two request bodies differ beyond the order of their members"
        );
        // The recorded body is the pin's, and it has to agree with the line the
        // digest is over as well as with the port's: a body whose members were
        // not the ones the line names would otherwise pass the comparison above
        // only by also changing the port's.
        let sent = read_sent(recorded);
        assert_eq!(sent.method, "grid_instant_message", "{id}");
        assert_eq!(
            sent.members.len(),
            read_sent(&mine).members.len(),
            "{id}: the member counts differ"
        );
    }
}

#[test]
fn refuses_outside_sizes() {
    let agent = uuid_str("bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb");
    let mut im = GridInstantMessage::new(Uuid::nil(), agent);
    im.message = "x".repeat(65_537);
    let err = MessageTransfer::default().send(&im, false).unwrap_err();
    assert_eq!(err.bound, Bound::Message);
    assert_eq!(err.observed, 65_537);

    im.message = "m".to_owned();
    im.from_agent_name = "n".repeat(1_025);
    let err = MessageTransfer::default().send(&im, false).unwrap_err();
    assert_eq!(err.bound, Bound::Name);

    im.from_agent_name = "A".to_owned();
    im.binary_bucket = vec![1; 65_537];
    let err = MessageTransfer::default().send(&im, false).unwrap_err();
    assert_eq!(err.bound, Bound::Bucket);

    let mut fields = InboundFields::empty();
    fields.from_agent_id = Some("x".repeat(4_097));
    fields.to_agent_id = Some(agent.to_string());
    fields.im_session_id = Some(agent.to_string());
    fields.timestamp = Some("1".to_owned());
    fields.from_agent_name = Some("A".to_owned());
    fields.message = Some("m".to_owned());
    fields.dialog = Some("AA==".to_owned());
    fields.from_group = Some("FALSE".to_owned());
    fields.offline = Some("AA==".to_owned());
    fields.parent_estate_id = Some("1".to_owned());
    fields.position_x = Some("0".to_owned());
    fields.position_y = Some("0".to_owned());
    fields.position_z = Some("0".to_owned());
    fields.region_id = Some(agent.to_string());
    fields.binary_bucket = Some(String::new());
    let err = MessageTransfer::default()
        .accept(&fields, None)
        .unwrap_err();
    assert_eq!(err.bound, Bound::Field);
    assert_eq!(err.observed, 4_097);
}
