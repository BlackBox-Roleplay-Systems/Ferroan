// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// Two stances, and the split is the point of the file.
//
// `wire` and `route` are recorded from a model of the pin. The outbound send at
// `MessageTransferModule.SendInstantMessage` 140-184 reaches its grid branch
// through `PresenceService` and `GridService`, both null on a scene that was
// never loaded, and `Util.FireAndForget`'s worker would dial a region the
// fixture cannot name; so `Route` walks the same decisions in this file and the
// fixture README says so.
//
// `inbound` and `deliver` are recorded from the pin's own assemblies.
// `processXMLRPCGridInstantMessage` 213-434 runs over bare scenes holding seated
// presences, `InstantMessageModule` is subscribed to each scene's event manager
// the way `RegionLoaded` 76-97 subscribes it, and a recording `IClientAPI` on
// every seated root hears the packet the subscription would send. Q868's finding
// 7 was that neither pinned handler executed and that the recording could
// therefore reproduce production's own subscriber omission; the two kinds below
// are the answer to it.
//
// The runtime gate at the top is not decoration: the digest pins the runtime
// beside the pin, and a roll-forward to a later patch would record a second's
// difference as a behavioural one.

using System.Collections;
using System.Diagnostics;
using System.Globalization;
using System.Net;
using System.Reflection;
using System.Security.Cryptography;
using System.Text;
using System.Text.Json;
using Nini.Config;
using Nwc.XmlRpc;
using OpenMetaverse;
using OpenSim.Framework;
using OpenSim.Framework.Servers.HttpServer;
using OpenSim.Region.CoreModules.Avatar.InstantMessage;
using OpenSim.Region.CoreModules.Avatar.Inventory.Transfer;
using OpenSim.Region.CoreModules.Avatar.Lure;
using OpenSim.Region.Framework.Interfaces;
using OpenSim.Region.Framework.Scenes;
using OpenSim.Services.Interfaces;

if (args.Length < 3)
{
    Console.Error.WriteLine("usage: InstantMessageOracle cases.json digest.json literals.json");
    return 1;
}

var description = System.Runtime.InteropServices.RuntimeInformation.FrameworkDescription;
if (!description.Contains("10.0.14", StringComparison.Ordinal))
{
    Console.Error.WriteLine("runtime " + description);
    return 1;
}

// The pin the digest is labelled with is measured here and not asserted. This
// oracle has no xtask runner, so it builds whatever the reference root's
// `OpenSim-Tranquillity` checkout holds; the run stops when that checkout is not
// at the revision `docs/REFERENCES.md` records for it, rather than writing a
// digest under a pin it was not built at.
string pin;
string mismatch = ReferenceCheck(out pin);
if (mismatch != null)
{
    Console.Error.WriteLine("instant-message: " + mismatch);
    return 1;
}

var culture = CultureInfo.GetCultureInfo("en-US");
CultureInfo.CurrentCulture = culture;
CultureInfo.CurrentUICulture = culture;
// Seating a presence reaches `ScenePresenceAnimator`, whose static constructor
// reads `data/avataranimations.xml` from the working directory rather than from
// the assembly's own folder. The three arguments are resolved first, because
// they are given relative to wherever the run was started.
string casesPath = Path.GetFullPath(args[0]);
string digestPath = Path.GetFullPath(args[1]);
string literalsPath = Path.GetFullPath(args[2]);
Directory.SetCurrentDirectory(AppContext.BaseDirectory);

// Every dialog this harness reads off the pinned enum, whether or not a recorded
// case carries it: the enum is declared in the OpenMetaverse assembly and not
// anywhere in the pin's `Source/`, so a byte typed by hand would be a guess. The
// two offers are read off it for that reason as the rest are, and eleven `offer`
// cases now reach them through
// `InventoryTransferModule.OnGridInstantMessage` 429-506.
string dialogs = string.Join(",", new[]
{
    ((byte)InstantMessageDialog.MessageFromAgent).ToString(CultureInfo.InvariantCulture),
    ((byte)InstantMessageDialog.MessageFromObject).ToString(CultureInfo.InvariantCulture),
    ((byte)InstantMessageDialog.GodLikeRequestTeleport).ToString(CultureInfo.InvariantCulture),
    // Q907's two modules. The four answers are what `InventoryTransferModule`
    // 507-512 posts unchanged, the two offers are the cases 429-506 that read the
    // recipient's copy, and the three invitations are what `LureModule` 203-213
    // forwards.
    ((byte)InstantMessageDialog.InventoryOffered).ToString(CultureInfo.InvariantCulture),
    ((byte)InstantMessageDialog.InventoryAccepted).ToString(CultureInfo.InvariantCulture),
    ((byte)InstantMessageDialog.InventoryDeclined).ToString(CultureInfo.InvariantCulture),
    ((byte)InstantMessageDialog.TaskInventoryOffered).ToString(CultureInfo.InvariantCulture),
    ((byte)InstantMessageDialog.TaskInventoryAccepted).ToString(CultureInfo.InvariantCulture),
    ((byte)InstantMessageDialog.TaskInventoryDeclined).ToString(CultureInfo.InvariantCulture),
    ((byte)InstantMessageDialog.RequestTeleport).ToString(CultureInfo.InvariantCulture),
    ((byte)InstantMessageDialog.RequestLure).ToString(CultureInfo.InvariantCulture),
});

JsonDocument document;
try
{
    document = JsonDocument.Parse(File.ReadAllText(casesPath));
}
catch (Exception ex)
{
    Console.Error.WriteLine(ex.Message);
    return 1;
}

if (document.RootElement.ValueKind != JsonValueKind.Array || document.RootElement.GetArrayLength() == 0)
{
    Console.Error.WriteLine("no cases");
    return 1;
}

// Five controls run before any case is recorded, and any one failing stops the
// run. The handler's catch-all at 425-429 answers `InstantMessageResponse(false)`
// for a wiring failure exactly as it answers a refusal, and `EventManager` 2136
// -2140 swallows a delegate that throws and carries on, so a harness whose
// subscription never ran, or whose recording client was never reached, would
// still write a digest that reads like a record of the pin.
//
// The first control says the pinned dispatch ran, the pinned subscription ran
// with it, and the recording client heard the packet: dialog 0 over one seated
// root raises once and delivers once. The second says the subscription's switch
// at 146-156 refused a dialog the raise loop still raised on, which is the case
// that tells event dispatch apart from the text-only filter: dialog 3 raises
// once and delivers nothing.
//
// The third and fourth say Q907's two modules are subscribed and reach the
// recording client, which is the other half of the same claim: dialog 5 raises
// once and delivers once through `InventoryTransferModule` 507-512, and dialog
// 22 raises once and delivers once through `LureModule` 203-213. Without them a
// digest whose new cases all read `filter=none` would be indistinguishable from
// a harness that never wired either module.
//
// The fifth says the two things only an offer reaches: that an `IInventoryService`
// is registered on the scene, so `Scene.InventoryService` 636-650 answers a row
// instead of throwing into 2136-2140's catch, and that the recording client has a
// `SendBulkUpdateInventory` arm, so the update at 451, 461, 486 or 495 is recorded
// ahead of the message at 469 or 504. Dialog 9 with the inventory block present
// raises once, delivers once, reads the folder and answers it, and calls the
// client `update,message` in that order. Without it every offer line would read
// `read=- updates=0 order=none`, which is the shape 474-475's empty bucket gives
// and not tellable apart from a harness that never wired the read at all.
//
// None of the five is in `cases.json`; they are written here so that a change to
// the fixture cannot change what the harness has to prove about itself.
string control = Control("delivers", "AA==", 1, 1);
if (control == null)
    control = Control("refuses", "Aw==", 1, 0);
if (control == null)
    control = Control("inventory answers", "BQ==", 1, 1);
if (control == null)
    control = Control("teleport invitations", "Fg==", 1, 1);
if (control == null)
    control = OfferControl("task inventory offered", "CQ==", "CP////////////////////8=");
if (control != null)
{
    Console.Error.WriteLine(control);
    return 1;
}

var canonical = new StringBuilder();
var lines = new List<(string Id, string Line)>();
foreach (var item in document.RootElement.EnumerateArray())
{
    string id = item.GetProperty("id").GetString();
    string kind = item.GetProperty("kind").GetString();
    string line = kind switch
    {
        "wire" => Wire(item),
        "route" => Route(item),
        "inbound" => Inbound(item),
        "deliver" => Deliver(item),
        "offer" => Offer(item),
        _ => null,
    };
    if (line == null)
    {
        Console.Error.WriteLine("kind " + kind);
        return 1;
    }
    lines.Add((id, line));
    canonical.Append(line);
    canonical.Append('\n');
}

string digest = Convert.ToHexString(SHA256.HashData(Encoding.UTF8.GetBytes(canonical.ToString()))).ToLowerInvariant();
// The diff aid the Rust test reads under the same name. Two hashes that differ
// say nothing about which line moved; the recorded text beside them does.
if (Environment.GetEnvironmentVariable("FERROAN_IM_CANONICAL") is { } canonicalPath)
    File.WriteAllText(canonicalPath, canonical.ToString());
var digestJson = new Dictionary<string, object>
{
    ["runtime"] = "10.0.14",
    // The revision the assemblies below were built from, read off the checkout
    // they were built from and required to match `docs/REFERENCES.md`'s main row
    // before any case ran. The four files
    // `crates/ferroan-region/src/instant_message.rs` names in its port notice are
    // byte-identical at the older pin too, and so is every file this harness
    // executes except three whose differences are off the message path;
    // `docs/found/Q868.md` records the comparison.
    ["pin"] = pin,
    ["culture"] = "en-US",
    ["cases"] = lines.Count,
    ["dialogs"] = dialogs,
    ["digest"] = digest,
};
// The sample carries every `inbound`, `deliver` and `offer` case, whose lines are
// the observations, and eight of the sixteen `route` ones with both `wire` ones.
// The split is asserted and not left to the digest:
// `crates/ferroan-region/tests/instant_message_fixtures.rs` requires every kind
// the recorder knows to appear and no `inbound`, `deliver` or `offer` case to be
// missing, so a kind cannot be added to the cases without its bytes being
// recorded beside the digest. Which eight `route` cases the sample leaves out is
// not claimed here, because the fixture does not say so either; the sixteen lines
// are all under the digest and `FERROAN_IM_CANONICAL` writes them out.
var literalIds = new HashSet<string>
{
    "object-wire", "bits-wire", "zero-agent", "muted", "root-before-child",
    "grid-ok", "grid-retry", "cache-stays", "no-scene", "handler-object",
    "in-local", "in-numbers", "in-missing", "in-key", "in-god", "in-loopback",
    "in-mapped", "in-script", "in-250", "in-unhandled", "in-deleted", "in-bad",
    "in-empty-scenes",
    "del-agent", "del-object", "del-typing", "del-stop-typing", "del-busy",
    "del-invitation", "del-session", "del-twice", "del-child-only",
    "del-god-trusted", "del-teleport-untrusted",
    // Q907's two modules: the four answers `InventoryTransferModule` 507-512 posts
    // unchanged, the three invitations `LureModule` 203-213 forwards, and the two
    // offers at 429-506 the eleven cases below record. A module gate is still not
    // a case here: it moves only `filter`, which the port could answer only by
    // restating a config rule.
    "del-answer-accepted", "del-answer-declined", "del-answer-task-accepted",
    "del-answer-task-declined", "del-invite-teleport", "del-invite-god",
    "del-invite-lure",
    // The two offers, `InventoryTransferModule.OnGridInstantMessage` 429-471 for
    // dialog 4 and 472-506 for dialog 9: the row found and the row missing on
    // each branch, the two refusals that read nothing, and the empty bucket that
    // refuses before it reads. Every one of them is in the sample, because the
    // test above requires no `offer` case to be missing.
    "off-folder", "off-item", "off-folder-missing", "off-item-missing",
    "off-short", "off-link",
    "off-task-folder", "off-task-item", "off-task-folder-missing",
    "off-task-item-missing", "off-task-empty",
};
var literalCases = new List<object>();
foreach (var row in lines)
{
    if (literalIds.Contains(row.Id))
        literalCases.Add(new Dictionary<string, string> { ["id"] = row.Id, ["line"] = row.Line });
}
var literalJson = new Dictionary<string, object> { ["cases"] = literalCases };
var options = new JsonSerializerOptions { WriteIndented = true };
File.WriteAllText(digestPath, JsonSerializer.Serialize(digestJson, options) + "\n");
File.WriteAllText(literalsPath, JsonSerializer.Serialize(literalJson, options) + "\n");
Console.WriteLine(digest);
Console.WriteLine("cases " + lines.Count.ToString(CultureInfo.InvariantCulture));
return 0;

static string Wire(JsonElement item)
{
    string key = item.GetProperty("message_key").GetString() ?? "";
    string from = Guid.Parse(item.GetProperty("from").GetString()).ToString();
    string to = Guid.Parse(item.GetProperty("to").GetString()).ToString();
    string session = UUID.Zero.ToString();
    string im = Guid.Parse(item.GetProperty("session").GetString()).ToString();
    uint timestamp = item.GetProperty("timestamp").GetUInt32();
    uint estate = item.GetProperty("estate").GetUInt32();
    byte dialog = item.GetProperty("dialog").GetByte();
    byte offline = item.GetProperty("offline").GetByte();
    bool fromGroup = item.GetProperty("from_group").GetBoolean();
    string region = new UUID(Guid.Parse(item.GetProperty("region").GetString())).ToString();
    byte[] bucket = Bytes(item.GetProperty("bucket"));
    string posX;
    string posY;
    string posZ;
    if (item.TryGetProperty("position_bits", out var bits) && bits.ValueKind == JsonValueKind.Array)
    {
        posX = BitConverter.UInt32BitsToSingle(bits[0].GetUInt32()).ToString();
        posY = BitConverter.UInt32BitsToSingle(bits[1].GetUInt32()).ToString();
        posZ = BitConverter.UInt32BitsToSingle(bits[2].GetUInt32()).ToString();
    }
    else
    {
        var position = item.GetProperty("position");
        posX = ((float)position[0].GetDouble()).ToString();
        posY = ((float)position[1].GetDouble()).ToString();
        posZ = ((float)position[2].GetDouble()).ToString();
    }
    string dialogText = Convert.ToBase64String(new[] { dialog }, Base64FormattingOptions.None);
    string offlineText = Convert.ToBase64String(new[] { offline }, Base64FormattingOptions.None);
    string bucketText = Convert.ToBase64String(bucket, Base64FormattingOptions.None);
    string shownBucket = bucketText.Length == 0 ? "-" : bucketText;
    string shownKey = key.Length == 0 ? "-" : key;
    string name = item.GetProperty("name").GetString() ?? "";
    string message = item.GetProperty("message").GetString() ?? "";
    return "WIRE " + item.GetProperty("id").GetString()
        + " from=" + from
        + " to=" + to
        + " session=" + session
        + " im=" + im
        + " timestamp=" + timestamp.ToString()
        + " estate=" + estate.ToString()
        + " dialog=" + dialogText
        + " offline=" + offlineText
        + " group=" + (fromGroup ? "TRUE" : "FALSE")
        + " pos=" + posX + "," + posY + "," + posZ
        + " region=" + region
        + " bucket=" + shownBucket
        + " key=" + shownKey
        + " handle=0"
        + " name=" + name
        + " message=" + message;
}

static string Route(JsonElement item)
{
    var world = World.Read(item);
    var report = world.Send(World.ParseUuid(item.GetProperty("to").GetString()), Bool(item, "muted"), item.TryGetProperty("dialog", out var dialog) ? dialog.GetByte() : (byte)19);
    return "ROUTE " + item.GetProperty("id").GetString()
        + " delivery=" + report.Delivery
        + " scene=" + report.Scene
        + " result=" + report.Result
        + " undelivered=" + (report.Undelivered ? "yes" : "no")
        + " cache=" + report.Cache
        + " tried=" + report.Tried
        + " no_scene=" + (report.NoScene ? "yes" : "no");
}

/// One inbound case, recorded. `success` is the reply the handler wrote into its
/// `XmlRpcResponse` at 441-448, `raise` how many times the loop at 402-411 fired
/// the scene's incoming event, and `unhandled` whether 412-422 fired the
/// unhandled event instead. `scenes` names the scenes either event fired on: the
/// raise list when something raised, and otherwise the one scene 412-422 names,
/// which the pin writes as `m_Scenes[0]` and not as every scene.
///
/// Every field after `scenes` is `-` when nothing was built. A refusal before
/// 379-400 leaves no `GridInstantMessage` at all, and the exception paths lose
/// the one that was built, so a zero there would be a value nobody parsed.
///
/// `timestamp` says `filled` when the subscription's 162-163 replaced a zero with
/// the clock, as `stamp` does on the deliver line: the second is not recorded, so
/// the digest pins the branch and not the wall clock.
static string Inbound(JsonElement item)
{
    Run run = Drive(item);
    GridInstantMessage built = run.Bound ?? run.Unbound;
    bool parsed = built != null;
    return "IN " + item.GetProperty("id").GetString()
        + " success=" + (run.Success ? "TRUE" : "FALSE")
        + " raise=" + Count(run.Raises)
        + " unhandled=" + Count(run.Unhandled)
        + " scenes=" + SceneList(run)
        + " pos=" + (parsed
            ? Pos(built.Position.X) + "," + Pos(built.Position.Y) + "," + Pos(built.Position.Z)
            : "-,-,-")
        + " dialog=" + (parsed ? Number(built.dialog) : "-")
        + " offline=" + (parsed ? Number(built.offline) : "-")
        + " timestamp=" + (parsed ? Stamp(run, built) : "-")
        + " estate=" + (parsed ? Number(built.ParentEstateID) : "-")
        + " group=" + (parsed ? (built.fromGroup ? "TRUE" : "FALSE") : "-")
        + " from=" + (parsed ? built.fromAgentID.ToString() : "-")
        + " to=" + (parsed ? built.toAgentID.ToString() : "-")
        + " message=" + (parsed ? Count(built.message?.Length ?? 0) : "-")
        + " bucket=" + (parsed ? Count(built.binaryBucket?.Length ?? 0) : "-");
}

/// One deliver case, recorded from the same run. `filter` is the subscription's
/// switch and `raise` is the loop's, and the pin runs the switch only when the
/// loop raised: `OnInstantMessage` is reached from `OnGridInstantMessage`
/// 196-204, which `EventManager` 2125-2144 invokes per raise. A case with no
/// raise therefore shows `none` whatever its dialog.
///
/// `filter=pass` means the recording client on a seated root received the packet,
/// which `SendInstantMessage` 168 writes. That is the whole local delivery chain
/// and not the switch alone, so a mute or a presence the chain cannot reach would
/// read `none` too; the two controls above are what says the chain works, and
/// `del-god-trusted` and `del-invitation` are the cases that tell a raise the
/// switch refused apart from a raise it passed.
static string Deliver(JsonElement item)
{
    Run run = Drive(item);
    GridInstantMessage built = run.Bound ?? run.Unbound;
    bool parsed = built != null;
    return "DEL " + item.GetProperty("id").GetString()
        + " success=" + (run.Success ? "TRUE" : "FALSE")
        + " raise=" + Count(run.Raises)
        + " unhandled=" + Count(run.Unhandled)
        + " filter=" + (run.Sent.Count > 0 ? "pass" : "none")
        + " dialog=" + (parsed ? Number(built.dialog) : "-")
        + " offline=" + (parsed ? Number(built.offline) : "-")
        + " stamp=" + (parsed ? Stamp(run, built) : "-")
        + " to=" + (parsed ? built.toAgentID.ToString() : "-");
}

/// One offer case, recorded from the same run `Deliver` runs, over the same first
/// eight fields and for the same reasons.
///
/// The five fields after `to` are what the offer path adds, and not one of them is
/// read off the case: `read` and `copy` are written by the inventory proxy at the
/// moment the pin calls it, `updates` and `order` by the recording client's two
/// arms, and `bucket` by the message the run left behind.
///
/// `read` names the read the pin actually made -- `GetFolder` at 445 or 483,
/// `GetItem` at 457 or 491 -- and `-` when it made none, which is 431-432's short
/// bucket, 436-437's link and 474-475's empty one. `copy` says whether that read
/// answered a row. `no` is 447-448 and 459-460's `return` on dialog 4, and on
/// dialog 9 it is 485-486 and 493-495's skipped update, which still posts at 504.
///
/// `order` is the literal sequence of the calls the pin makes on the recipient
/// client, in the order it makes them, and `none` when it made neither: the
/// update at 451 or 461 ahead of the message at 469 on dialog 4, the update at
/// 486 or 495 ahead of the message at 504 on dialog 9.
///
/// `bucket` is the length the message carries *after* the run and not the length
/// the wire carried, because 465-467 replaces the bucket with the asset type and
/// the copy id before 469 sends it and 499-502 truncates it to its first byte
/// before 504 does. It is the same post-mutation value `Inbound` prints. On
/// dialog 4 it is 17 whatever went in, and the copy id written at 467 is the row's
/// own `ID` and not the id the bucket named, which is where a port that reads the
/// bytes rather than their length would see the difference.
static string Offer(JsonElement item)
{
    Run run = Drive(item);
    GridInstantMessage built = run.Bound ?? run.Unbound;
    bool parsed = built != null;
    return "OFF " + item.GetProperty("id").GetString()
        + " success=" + (run.Success ? "TRUE" : "FALSE")
        + " raise=" + Count(run.Raises)
        + " unhandled=" + Count(run.Unhandled)
        + " filter=" + (run.Sent.Count > 0 ? "pass" : "none")
        + " dialog=" + (parsed ? Number(built.dialog) : "-")
        + " offline=" + (parsed ? Number(built.offline) : "-")
        + " stamp=" + (parsed ? Stamp(run, built) : "-")
        + " to=" + (parsed ? built.toAgentID.ToString() : "-")
        + " read=" + run.Read
        + " copy=" + run.Copy
        + " updates=" + Count(run.Updates.Count)
        + " order=" + (run.Calls.Count == 0 ? "none" : string.Join(",", run.Calls))
        + " bucket=" + (parsed ? Count(built.binaryBucket?.Length ?? 0) : "-");
}

static string Control(string name, string dialog, int raises, int sent)
{
    using JsonDocument canary = JsonDocument.Parse(Canary(dialog));
    Run run = Drive(canary.RootElement);
    if (!run.Success)
        return "control '" + name + "' answered success=FALSE";
    if (run.Raises != raises)
        return "control '" + name + "' raised " + Count(run.Raises) + ", want " + Count(raises);
    if (run.Sent.Count != sent)
        return "control '" + name + "' delivered to " + Count(run.Sent.Count) + " clients, want " + Count(sent);
    return null;
}

/// The fifth control, and the two things the other four cannot witness: an
/// `IInventoryService` registered on the scene and a `SendBulkUpdateInventory`
/// arm on the recording client. Both failures are silent where the first four are
/// not. `Scene.InventoryService` 636-650 throws when nothing is registered, and
/// the throw leaves through `EventManager` 2136-2140's per-delegate catch, so a
/// run with no proxy records `read=-` and a delivery the pin never refused; and a
/// client proxy with no bulk-update arm would throw the same way at 451, 461, 486
/// or 495 and lose the message at 469 or 504 with it, because both calls are in
/// one delegate. What the control asks for is the shape `off-task-folder` has:
/// dialog 9, a seventeen-byte folder bucket, the inventory block present, and the
/// client called `update` then `message`.
static string OfferControl(string name, string dialog, string bucket)
{
    using JsonDocument canary = JsonDocument.Parse(OfferCanary(dialog, bucket));
    Run run = Drive(canary.RootElement);
    if (!run.Success)
        return "control '" + name + "' answered success=FALSE";
    if (run.Raises != 1)
        return "control '" + name + "' raised " + Count(run.Raises) + ", want 1";
    if (run.Sent.Count != 1)
        return "control '" + name + "' delivered to " + Count(run.Sent.Count) + " clients, want 1";
    if (run.Updates.Count != 1)
        return "control '" + name + "' sent " + Count(run.Updates.Count) + " bulk updates, want 1";
    if (run.Read != "folder" || run.Copy != "yes")
        return "control '" + name + "' read " + run.Read + " and copied " + run.Copy + ", want folder and yes";
    string calls = run.Calls.Count == 0 ? "nothing" : string.Join(",", run.Calls);
    if (calls != "update,message")
        return "control '" + name + "' called the client " + calls + ", want update,message";
    return null;
}

/// The control's case: the shape `del-agent` has, with the dialog the control
/// asks for. Written out rather than read from the fixture so that the fixture
/// cannot be edited into making the harness agree with itself.
static string Canary(string dialog) =>
    """
    {
      "id": "canary",
      "kind": "deliver",
      "scenes": [[{ "agent": "bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb", "child": false, "deleted": false }]],
      "fields": {
        "from_agent_id": "aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa",
        "to_agent_id": "bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb",
        "im_session_id": "cccccccc-cccc-cccc-cccc-cccccccccccc",
        "timestamp": "12",
        "from_agent_name": "A",
        "message": "hi",
        "dialog": "__DIALOG__",
        "from_group": "FALSE",
        "offline": "AQ==",
        "parent_estate_id": "4",
        "position_x": "1",
        "position_y": "-1",
        "position_z": "1.5",
        "region_id": "dddddddd-dddd-dddd-dddd-dddddddddddd",
        "binary_bucket": "Bw=="
      }
    }
    """.Replace("__DIALOG__", dialog);

/// The offer control's case: the shape `off-task-folder` has, with the dialog and
/// the bucket the control asks for. Written out rather than read from the fixture
/// for the reason `Canary`'s own comment gives, and carrying the `inventory` block
/// beside `fields` and not inside it, because `Request` 597-604 copies every
/// `fields` property into a hashtable and `FieldValue` 606-611 throws on a value
/// that is not a string or null.
static string OfferCanary(string dialog, string bucket) =>
    """
    {
      "id": "canary",
      "kind": "offer",
      "scenes": [[{ "agent": "bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb", "child": false, "deleted": false }]],
      "inventory": { "node": "eeeeeeee-eeee-eeee-eeee-eeeeeeeeeeee" },
      "fields": {
        "from_agent_id": "aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa",
        "to_agent_id": "bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb",
        "im_session_id": "eeeeeeee-eeee-eeee-eeee-eeeeeeeeeeee",
        "timestamp": "12",
        "from_agent_name": "A",
        "message": "hi",
        "dialog": "__DIALOG__",
        "from_group": "FALSE",
        "offline": "AQ==",
        "parent_estate_id": "4",
        "position_x": "1",
        "position_y": "-1",
        "position_z": "1.5",
        "region_id": "dddddddd-dddd-dddd-dddd-dddddddddddd",
        "binary_bucket": "__BUCKET__"
      }
    }
    """.Replace("__DIALOG__", dialog).Replace("__BUCKET__", bucket);

/// One run of the pinned handler over one case, and everything it observed.
///
/// The wiring order is the pin's. `MessageTransferModule.Initialise` 70-88 makes
/// the control-plane access and enables the module, `AddRegion` 90-101 registers
/// the interface on each scene, and `InstantMessageModule.RegionLoaded` 76-97
/// reads that interface back: a null there takes 85-93's branch, which removes
/// both subscriptions and disables the text module, so the transfer module has to
/// be added to every scene before the text module is loaded on any.
/// `PostInitialise` 103-109 is never called; it reads
/// `MainServer.Instance.DefaultServer`, which a fixture does not have.
static Run Drive(JsonElement item)
{
    var run = new Run();
    IConfigSource config = ConfigOf(item);
    var scenes = new List<FixtureScene>();

    JsonElement listed = item.TryGetProperty("scenes", out JsonElement found) ? found : default;
    int count = listed.ValueKind == JsonValueKind.Array ? listed.GetArrayLength() : 0;
    for (int index = 0; index < count; index++)
    {
        string name = "Fixture" + Count(index);
        // `System.Globalization` is imported for the culture and carries a
        // `RegionInfo` of its own, so the pin's type is named in full.
        var scene = new FixtureScene(new OpenSim.Framework.RegionInfo { RegionName = name }, config);
        // The presence service answers the one call the grid branch makes. A case
        // whose recipient is seated but deleted is skipped at `SendInstantMessage`
        // 161 and falls through to 183, which enqueues a job whose worker reads
        // `PresenceService` at 519: `m_Scenes[0].RequestModuleInterface` at 65, so
        // with nothing registered it is null and the worker throws a
        // NullReferenceException that 475-478 catches and logs. Registering a
        // service that answers no presence keeps the branch running and takes the
        // swallowed exception out of the run, which is what makes `in-deleted`
        // deterministic rather than merely silent. The outcome of that branch is
        // not recorded: `HandleUndeliverableMessage` 186-205 answers
        // `result(false)` and the subscription's own delegate at 167 returns
        // without writing anything when the client is null, which the grid path
        // always is.
        scene.RegisterModuleInterface<IPresenceService>(InputProxy.For<IPresenceService>(
            (method, _) => method == "GetAgents" ? null : throw Unexpected(method)));
        // Q907's offers read the recipient's inventory through
        // `Scene.InventoryService`, which is `Scene.cs` 636-650: it asks the scene
        // for the interface and throws when nothing answers, so a scene without one
        // takes 445, 457, 483 or 491 into a throw that leaves through
        // `EventManager` 2136-2140's catch and records as a pin that refused. The
        // proxy is registered on every scene of every case and not only on the
        // offers, because a case that never reads it is unaffected either way and
        // the alternative is a fixture whose wiring depends on its own kind.
        scene.RegisterModuleInterface<IInventoryService>(InventoryProxy(run, item));
        scenes.Add(scene);
        JsonElement agents = listed[index];
        for (int slot = 0; slot < agents.GetArrayLength(); slot++)
        {
            JsonElement agent = agents[slot];
            Seat(scene, agent.GetProperty("agent").GetString(),
                !agent.GetProperty("child").GetBoolean(),
                agent.GetProperty("deleted").GetBoolean(), run);
        }
    }

    var transfer = new FixtureTransfer();
    transfer.Initialise(config);
    foreach (FixtureScene scene in scenes)
        transfer.AddRegion(scene);
    foreach (FixtureScene scene in scenes)
        transfer.RegionLoaded(scene);

    // Q907's two. `InventoryTransferModule.m_Enabled` starts true (48) and its
    // `Initialise` 52-66 turns it off only when the section names another
    // handler, while `LureModule.m_Enabled` starts false (46) and its 48-58 turns
    // it on only when the section names it. The two read the same section in
    // opposite directions, so `ConfigOf` names both and every case here runs a
    // region whose section leaves both modules subscribed.
    var inventory = new InventoryTransferModule();
    inventory.Initialise(config);
    var lure = new LureModule();
    lure.Initialise(config);

    var text = new InstantMessageModule();
    text.Initialise(config);
    foreach (FixtureScene scene in scenes)
        text.AddRegion(scene);

    // The recorder attached before the subscription copies out the timestamp the
    // raised message carries. Both handlers hold the one instance the loop built
    // at 379-400, so 162-163's edit is visible to the recorder after it and the
    // comparison has to be against the wire's value and not against a second
    // copy taken later.
    for (int index = 0; index < scenes.Count; index++)
    {
        int slot = index;
        scenes[index].EventManager.OnIncomingInstantMessage += message =>
        {
            run.Raises++;
            if (!run.Scenes.Contains(slot))
                run.Scenes.Add(slot);
            if (run.Bound == null)
            {
                run.Bound = message;
                run.WireTimestamp = message.timestamp;
            }
        };
        text.RegionLoaded(scenes[index]);
        // Q907's two subscribe here rather than above the recorder, so
        // `run.Bound` still holds the message as the wire carried it and
        // `run.After` is taken after every subscriber the pin has at this point
        // has run. The pin loads every module's `AddRegion` before any
        // `RegionLoaded`; over one scene each that is the same order, and over
        // more it differs only in when `m_Scenelist` grows, which 416-421 walks
        // after every subscription is in place either way.
        inventory.AddRegion(scenes[index]);
        inventory.RegionLoaded(scenes[index]);
        lure.AddRegion(scenes[index]);
        lure.RegionLoaded(scenes[index]);
        scenes[index].EventManager.OnIncomingInstantMessage += message => run.After = message;
        scenes[index].EventManager.OnUnhandledInstantMessage += message =>
        {
            run.Unhandled++;
            if (!run.UnhandledScenes.Contains(slot))
                run.UnhandledScenes.Add(slot);
            run.Unbound ??= message;
        };
    }

    XmlRpcResponse response = transfer.Accept(Request(item), Caller(item));
    run.Success = (string)((Hashtable)response.Value)["success"] == "TRUE";
    return run;
}

/// The settings the two modules read: `[Messaging]` for the module names and the
/// message key, and `[Network] ControlPlaneTrustedHosts` for the published set
/// `ControlPlaneAccess` 277-294 reads. A case with no `trusted` gets no
/// `[Network]` section, so `AddConfiguredLocalHost` 299-306 returns at 302 and no
/// name is ever looked up: `m_names` stays empty and `LookUpNamesAgain` 151 stops
/// at its first test, which keeps a run off the DNS.
static IConfigSource ConfigOf(JsonElement item)
{
    var config = new IniConfigSource();
    config.AddConfig("Messaging");
    config.Configs["Messaging"].Set("MessageTransferModule", "MessageTransferModule");
    config.Configs["Messaging"].Set("InstantMessageModule", "InstantMessageModule");
    // Q907's two, on the keys `InventoryTransferModule.Initialise` 58-60 and
    // `LureModule.Initialise` 52 read, each set to the name its own comparison
    // passes. The section is present for every case, so neither takes the
    // null-section branch at 54 and 50; naming itself leaves the first on and
    // turns the second on. A case that named another handler would turn one off,
    // and no case here does: a module gate is the port's own config fold, which
    // `crates/ferroan-region/src/config.rs` reads and its tests drive, and this
    // line has no field that would record it.
    config.Configs["Messaging"].Set("InventoryTransferModule", "InventoryTransferModule");
    config.Configs["Messaging"].Set("LureModule", "LureModule");
    if (item.TryGetProperty("message_key", out JsonElement key) && key.ValueKind == JsonValueKind.String)
        config.Configs["Messaging"].Set("MessageKey", key.GetString());
    if (item.TryGetProperty("trusted", out JsonElement trusted) && trusted.ValueKind == JsonValueKind.Array)
    {
        var parts = new List<string>();
        foreach (JsonElement entry in trusted.EnumerateArray())
            parts.Add(entry.GetString());
        config.AddConfig("Network");
        config.Configs["Network"].Set("ControlPlaneTrustedHosts", string.Join(",", parts));
    }
    return config;
}

/// The caller the handler judges at 303-304. `ScriptRequestEndPoint` is the type
/// `IsTrustedCaller` 218 refuses on, so a script's call is built as one and not
/// as an address that happens to be trusted.
static IPEndPoint Caller(JsonElement item)
{
    if (!item.TryGetProperty("caller", out JsonElement caller) || caller.ValueKind != JsonValueKind.Object)
        return null;
    var endpoint = new IPEndPoint(IPAddress.Parse(caller.GetProperty("address").GetString()), 30000);
    if (caller.TryGetProperty("script", out JsonElement script) && script.GetBoolean())
        return new ScriptRequestEndPoint(endpoint);
    return endpoint;
}

/// The request the handler reads at 241. Every value the pin's hashtable holds is
/// a string, and `message` may be `null`, which 287-289 coerces to empty; a
/// number or an object here would be a fixture the pin could not have received.
static XmlRpcRequest Request(JsonElement item)
{
    JsonElement fields = item.GetProperty("fields");
    var table = new Hashtable();
    foreach (JsonProperty property in fields.EnumerateObject())
        table[property.Name] = FieldValue(property.Value);
    return new XmlRpcRequest("grid_instant_message", new object[] { table });
}

static object FieldValue(JsonElement value) => value.ValueKind switch
{
    JsonValueKind.String => value.GetString(),
    JsonValueKind.Null => null,
    _ => throw Unexpected("field of kind " + value.ValueKind),
};

/// Seat one agent on one scene.
///
/// `CreateAndAddChildScenePresence` is `protected internal` at `SceneGraph.cs`
/// 716-746, so it is reached by reflection and the presence it makes is the same
/// kind the pin's own login path makes; `IsChildAgent` then decides whether the
/// raise loop at 402-411 and the delivery chain at 155-180 treat it as a root.
/// The presence constructor reads the account service at `ScenePresence.cs`
/// 1207-1208, so the proxy answers the sitter's own uuid with the null account a
/// real service answers for an unknown one and fails on any other call: a
/// question the fixture did not mean to ask has to be loud, not answered.
static void Seat(FixtureScene scene, string agentText, bool root, bool deleted, Run run)
{
    UUID agent = new(agentText);
    scene.RegisterModuleInterface<IUserAccountService>(InputProxy.For<IUserAccountService>(
        (method, args) => method == "GetUserAccount" && (UUID)args[1] == agent
            ? null
            : throw Unexpected(method)));
    ScenePresence presence = null;
    IClientAPI client = InputProxy.For<IClientAPI>((method, args) => method switch
    {
        "get_AgentId" => agent,
        "get_SceneAgent" => presence,
        "IsGroupMember" => false,
        "GetGroupPowers" => 0ul,
        "get_FirstName" => "Fixture",
        "get_LastName" => "Sitter",
        "get_StartPos" => Vector3.Zero,
        "get_StartFar" => 128f,
        "RefreshGroupMembership" => null,
        "SendInstantMessage" => Record(run, args),
        // Q907's offers. Both arms are on this one proxy because the pin makes both
        // calls on `user.ControllingClient`, and both have to be answered here for
        // the order at 451-469 and 486-504 to be the pin's and not this file's.
        "SendBulkUpdateInventory" => RecordUpdate(run, args),
        _ when method.StartsWith("add_", StringComparison.Ordinal) => null,
        _ => throw Unexpected(method),
    });
    MethodInfo add = typeof(SceneGraph).GetMethod("CreateAndAddChildScenePresence",
        BindingFlags.Instance | BindingFlags.NonPublic);
    presence = (ScenePresence)add.Invoke(scene.SceneGraph,
        new object[] { client, new AvatarAppearance(), PresenceType.User });
    presence.IsChildAgent = !root;
    if (deleted)
    {
        PropertyInfo flag = typeof(EntityBase).GetProperty("IsDeleted");
        flag.GetSetMethod(true).Invoke(presence, new object[] { true });
    }
}

/// What the pin writes to the recipient at `MessageTransferModule.cs` 168 or
/// 177, or at `InventoryTransferModule.cs` 469 or 504 for an offer. Recorded, not
/// forwarded: nothing else in the process is a client. `Sent` holds these packets
/// and nothing else, because `filter` counts them, so the inventory update goes to
/// its own list and the two together go to `Calls` in the order the pin made them.
static object Record(Run run, object[] args)
{
    run.Sent.Add((GridInstantMessage)args[0]);
    run.Calls.Add("message");
    return null;
}

/// What the pin writes to the recipient's inventory at `InventoryTransferModule.cs`
/// 451, 461, 486 or 495. Recorded and not inspected: the line carries a count and
/// not the row, and the row is whatever the case's `inventory` block built. The
/// node is held as `object` because one method name carries both declarations at
/// `IClientAPI.cs` 1209-1210 and the offer path only ever calls the single-node
/// one, so a cast here would assert more than the recording witnesses.
static object RecordUpdate(Run run, object[] args)
{
    run.Updates.Add(args[0]);
    run.Calls.Add("update");
    return null;
}

/// The inventory service the offers read through, and the only place `read` and
/// `copy` are written. Twenty-three members the interface declares and two the
/// offer path calls: `GetFolder` at 445 or 483 and `GetItem` at 457 or 491, and
/// `Unexpected(method)` for the other twenty-one, exactly as the presence and
/// account proxies do, so a question the fixture did not mean to ask is loud.
///
/// `inventory.node` names the row the service answers for *any* read, and it
/// deliberately differs from the uuid the bucket or the session names on the
/// dialog-4 cases: 465-467 writes the row's own `ID` into the bucket the pin sends,
/// so a case whose two ids agreed would record the same bytes whether or not the
/// rewrite ran. Only the length reaches this line, and the rewrite is therefore
/// witnessed by the port's own bytes and not by the digest.
///
/// Absent, or present with a null `node`, every read answers null: 447-448 and
/// 459-460's `return` on dialog 4, and 485-486 and 493-495's skipped update on
/// dialog 9, which still posts at 504.
static IInventoryService InventoryProxy(Run run, JsonElement item)
{
    string node = null;
    if (item.TryGetProperty("inventory", out JsonElement block)
        && block.ValueKind == JsonValueKind.Object
        && block.TryGetProperty("node", out JsonElement id)
        && id.ValueKind == JsonValueKind.String)
    {
        node = id.GetString();
    }
    return InputProxy.For<IInventoryService>((method, _) => method switch
    {
        "GetFolder" => InventoryRead(run, true, node),
        "GetItem" => InventoryRead(run, false, node),
        _ => throw Unexpected(method),
    });
}

/// One read, recorded as it happens and answered with the row the case asked for.
/// The row is built with the simplest initialiser that compiles and sets `ID`,
/// because `ID` is the only field the pin's own path reads off it -- 450 and 462
/// take it as the copy id -- and the rest goes straight to a client that records
/// it without looking.
static object InventoryRead(Run run, bool folder, string node)
{
    run.Read = folder ? "folder" : "item";
    if (node == null)
    {
        run.Copy = "no";
        return null;
    }
    UUID id = new(node);
    run.Copy = "yes";
    return folder ? new InventoryFolderBase(id) : new InventoryItemBase(id);
}

/// A call the fixture did not mean to answer. Written to the error stream before
/// it is thrown, because the handler's catch-all at 425-429 and `EventManager`'s
/// per-delegate catch at 2136-2140 both swallow the exception object and leave
/// nothing behind: a refusal that only throws would read as a pin refusing.
static Exception Unexpected(string what)
{
    Console.Error.WriteLine("unexpected fixture input: " + what);
    return new("unexpected fixture input: " + what);
}

static string Number(uint value) => value.ToString(CultureInfo.InvariantCulture);

static string Count(int value) => value.ToString(CultureInfo.InvariantCulture);

static string Pos(float value) => value.ToString(CultureInfo.InvariantCulture);

/// Whether 162-163 ran, and otherwise the timestamp the message holds.
static string Stamp(Run run, GridInstantMessage built)
{
    bool filled = run.After != null && built.timestamp != run.WireTimestamp;
    return filled ? "filled" : Number(built.timestamp);
}

/// The scenes the handler acted on: the raise list when something raised, and
/// otherwise the scene 412-422 named. The two cannot both be non-empty, because
/// the unhandled raise is inside `if (!successful)`.
static string SceneList(Run run)
{
    if (run.Scenes.Count > 0)
        return Join(run.Scenes);
    if (run.UnhandledScenes.Count > 0)
        return Join(run.UnhandledScenes);
    return "-";
}

static string Join(List<int> indices)
{
    var parts = new List<string>();
    foreach (int index in indices)
        parts.Add(Count(index));
    return string.Join(",", parts);
}

static bool Bool(JsonElement item, string name)
{
    return item.TryGetProperty(name, out var value) && value.ValueKind == JsonValueKind.True;
}

static byte[] Bytes(JsonElement array)
{
    var bytes = new byte[array.GetArrayLength()];
    int index = 0;
    foreach (var entry in array.EnumerateArray())
        bytes[index++] = entry.GetByte();
    return bytes;
}

/// The revision the compiled assemblies have to be from, and the reason they are
/// not when there is one. The three bindings — the assembly's `FerroanRef`
/// metadata, the revision `docs/REFERENCES.md` records for that checkout through
/// tools/oracle-pins, and the checkout's own HEAD — are the shape
/// `tools/group-chat-oracle` uses, with the roles the other way round: that
/// oracle's runner hands it a task-owned clone under `.scratch/oracle-sources`,
/// so there the metadata root is the clone, and here it is the shared checkout,
/// which is the case a guard against a moved checkout is for.
static string ReferenceCheck(out string pin)
{
    pin = null;
    string root = Assembly.GetEntryAssembly()?
        .GetCustomAttributes<AssemblyMetadataAttribute>()
        .FirstOrDefault(attribute => attribute.Key == "FerroanRef")?.Value;
    if (string.IsNullOrEmpty(root))
        return "the assembly carries no FerroanRef metadata; build it from the project, not a copied output";
    if (!Path.IsPathFullyQualified(root))
        return $"the reference root {root} is not an absolute path";
    try
    {
        pin = ReferencePins.Revision("OpenSim-Tranquillity");
    }
    catch (Exception error)
    {
        return error.Message;
    }
    string checkout = Path.Combine(root, "OpenSim-Tranquillity");
    if (!Directory.Exists(checkout))
        return $"the reference root names no OpenSim-Tranquillity checkout at {checkout}";
    string head = GitHead(checkout);
    if (head == null)
        return $"could not read the revision of {checkout}";
    return head == pin
        ? null
        : $"{checkout} is at {head}, so the sources compiled are not the pin {pin} this fixture would be labelled with";
}

/// One short-lived `git` at a fixed directory, reading no input and writing no
/// file. The process is disposed and waited for here, so a run leaves no child
/// behind whatever it answers.
static string GitHead(string directory)
{
    try
    {
        string[] arguments = ["rev-parse", "HEAD"];
        var start = new ProcessStartInfo("git", arguments)
        {
            WorkingDirectory = directory,
            RedirectStandardOutput = true,
            RedirectStandardError = true,
            UseShellExecute = false,
        };
        using var process = Process.Start(start);
        if (process == null)
            return null;
        string output = process.StandardOutput.ReadToEnd();
        process.WaitForExit();
        return process.ExitCode == 0 ? output.Trim() : null;
    }
    catch (Exception)
    {
        return null;
    }
}

/// The lightweight scene constructor provides a real graph and event manager
/// (`Scene.cs` 1243-1279); the config override answers the `Scene.Config` read at
/// `ScenePresence.cs` 1245.
sealed class FixtureScene(OpenSim.Framework.RegionInfo info, IConfigSource config) : Scene(info)
{
    protected override IConfigSource GetConfig() => config;
}

/// `processXMLRPCGridInstantMessage` is `protected virtual` at 213, so a subclass
/// exposes it without reflection and without a second copy of its body. Nothing
/// else here overrides it: `SendInstantMessage` is virtual too, and wrapping it
/// would put a test double between the pin's own subscription and the pin's own
/// delivery, which is the chain `filter` is meant to witness.
sealed class FixtureTransfer : MessageTransferModule
{
    public XmlRpcResponse Accept(XmlRpcRequest request, IPEndPoint remote)
        => processXMLRPCGridInstantMessage(request, remote);
}

/// Everything one run observed. `Bound` and `Unbound` are the message the raise
/// loop carried and the one 412-422 raised; both are null when the handler
/// returned before 379-400 or threw on the way out of it.
///
/// `Sent` is the message packets and nothing else, which is what `filter` counts
/// and what the four controls before the fifth check. The inventory updates are a
/// second list beside it, and `Calls` is the one ordered list both arms append to,
/// so `order` reads the pin's sequence and not one inferred from two counts.
///
/// `Read` and `Copy` are written by the inventory proxy and stay `-` on a run that
/// never asked the service anything, which is every case but the offers.
sealed class Run
{
    public bool Success;
    public int Raises;
    public int Unhandled;
    public readonly List<GridInstantMessage> Sent = new();
    public readonly List<object> Updates = new();
    public readonly List<string> Calls = new();
    public readonly List<int> Scenes = new();
    public readonly List<int> UnhandledScenes = new();
    public string Read = "-";
    public string Copy = "-";
    public GridInstantMessage Bound;
    public GridInstantMessage Unbound;
    public GridInstantMessage After;
    public uint WireTimestamp;
}

/// `DispatchProxy.Create` generates a subclass of this type, so it cannot be
/// sealed; the same shape is at `tools/parcel-ownership-oracle/Program.cs:701`.
class InputProxy : DispatchProxy
{
    private Func<string, object[], object> read;

    public static T For<T>(Func<string, object[], object> read) where T : class
    {
        T proxy = Create<T, InputProxy>();
        ((InputProxy)(object)proxy).read = read;
        return proxy;
    }

    protected override object Invoke(MethodInfo method, object[] args) => read(method.Name, args);
}

sealed class World
{
    public bool ToRootOnly;
    public bool Handler;
    public List<List<Agent>> Scenes = new();
    public List<List<string>> Pages = new();
    public HashSet<string> Regions = new();
    public HashSet<string> SendOk = new();
    public Dictionary<string, string> Cache = new();

    public static string ParseUuid(string text)
    {
        if (UUID.TryParse(text, out UUID id))
            return id.ToString();
        return UUID.Zero.ToString();
    }

    public static World Read(JsonElement item)
    {
        var world = new World();
        world.ToRootOnly = item.TryGetProperty("to_root_only", out var rootOnly) && rootOnly.ValueKind == JsonValueKind.True;
        world.Handler = item.TryGetProperty("handler", out var handler) && handler.ValueKind == JsonValueKind.True;
        if (item.TryGetProperty("scenes", out var scenes) && scenes.ValueKind == JsonValueKind.Array)
        {
            foreach (var scene in scenes.EnumerateArray())
            {
                var row = new List<Agent>();
                foreach (var agent in scene.EnumerateArray())
                {
                    row.Add(new Agent
                    {
                        Id = ParseUuid(agent.GetProperty("agent").GetString()),
                        Child = agent.GetProperty("child").GetBoolean(),
                        Deleted = agent.GetProperty("deleted").GetBoolean(),
                    });
                }
                world.Scenes.Add(row);
            }
        }
        if (item.TryGetProperty("presence_pages", out var pages) && pages.ValueKind == JsonValueKind.Array)
        {
            foreach (var page in pages.EnumerateArray())
            {
                var row = new List<string>();
                foreach (var id in page.EnumerateArray())
                    row.Add(ParseUuid(id.GetString()));
                world.Pages.Add(row);
            }
        }
        AddSet(item, "regions", world.Regions);
        AddSet(item, "send_ok", world.SendOk);
        if (item.TryGetProperty("cache", out var cache) && cache.ValueKind == JsonValueKind.Object)
        {
            foreach (var entry in cache.EnumerateObject())
                world.Cache[ParseUuid(entry.Name)] = ParseUuid(entry.Value.GetString());
        }
        return world;
    }

    public RouteReport Send(string to, bool muted, byte dialog)
    {
        var report = new RouteReport
        {
            Delivery = "none",
            Scene = "-",
            Result = "none",
            Cache = Cache.TryGetValue(to, out string cached) ? cached : "-",
            Tried = "-",
        };
        if (to == UUID.Zero.ToString())
            return report;
        if (muted)
        {
            report.Result = "true";
            return report;
        }
        int? child = null;
        for (int index = 0; index < Scenes.Count; index++)
        {
            Agent slot = null;
            foreach (var agent in Scenes[index])
            {
                if (agent.Id == to)
                {
                    slot = agent;
                    break;
                }
            }
            if (slot == null || slot.Deleted)
                continue;
            if (slot.Child)
                child = index;
            else
            {
                report.Delivery = "root";
                report.Scene = index.ToString(CultureInfo.InvariantCulture);
                report.Result = "true";
                return report;
            }
        }
        if (!ToRootOnly && child != null)
        {
            report.Delivery = "child";
            report.Scene = child.Value.ToString(CultureInfo.InvariantCulture);
            report.Result = "true";
            return report;
        }
        DeliverGrid(to, dialog, report);
        report.Cache = Cache.TryGetValue(to, out string after) ? after : "-";
        return report;
    }

    void DeliverGrid(string to, byte dialog, RouteReport report)
    {
        string prev = UUID.Zero.ToString();
        int lookupI = 0;
        var tried = new List<string>();
        for (int step = 0; step < 16; step++)
        {
            bool hasCache = Cache.TryGetValue(to, out string cached);
            bool lookup = !hasCache || prev == cached;
            string region;
            if (lookup)
            {
                var page = Page(lookupI);
                lookupI++;
                region = null;
                foreach (string id in page)
                {
                    if (id != UUID.Zero.ToString())
                    {
                        region = id;
                        break;
                    }
                }
                if (region == null || region == prev)
                {
                    Undeliverable(dialog, report, tried);
                    return;
                }
            }
            else
            {
                region = cached;
            }
            if (Scenes.Count == 0)
            {
                report.NoScene = true;
                report.Tried = tried.Count == 0 ? "-" : string.Join(",", tried);
                return;
            }
            if (!Regions.Contains(region))
            {
                Undeliverable(dialog, report, tried);
                return;
            }
            tried.Add(region);
            if (SendOk.Contains(region))
            {
                Cache[to] = region;
                report.Delivery = "grid";
                report.Result = "true";
                report.Tried = string.Join(",", tried);
                return;
            }
            prev = region;
        }
        Undeliverable(dialog, report, tried);
    }

    List<string> Page(int index)
    {
        if (Pages.Count == 0)
            return new List<string>();
        int slot = Math.Min(index, Pages.Count - 1);
        return Pages[slot];
    }

    void Undeliverable(byte dialog, RouteReport report, List<string> tried)
    {
        report.Tried = tried.Count == 0 ? "-" : string.Join(",", tried);
        if (Handler)
        {
            report.Undelivered = true;
            report.Result = dialog == 0 ? "true" : "false";
            return;
        }
        report.Result = "false";
    }

    static void AddSet(JsonElement item, string name, HashSet<string> into)
    {
        if (item.TryGetProperty(name, out var value) && value.ValueKind == JsonValueKind.Array)
        {
            foreach (var entry in value.EnumerateArray())
                into.Add(ParseUuid(entry.GetString()));
        }
    }
}

sealed class Agent
{
    public string Id;
    public bool Child;
    public bool Deleted;
}

sealed class RouteReport
{
    public string Delivery;
    public string Scene;
    public string Result;
    public bool Undelivered;
    public string Cache;
    public string Tried;
    public bool NoScene;
}
