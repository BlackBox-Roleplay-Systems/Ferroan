// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// Three stances, and the split is the point of the file.
//
// `wire` and `route` are recorded from a model of the pin. The outbound send at
// `MessageTransferModule.SendInstantMessage` 140-184 reaches its grid branch
// through `PresenceService` and `GridService`, both null on a scene that was
// never loaded, and `Util.FireAndForget`'s worker would dial a region the
// fixture cannot name; so `Route` walks the same decisions in this file and the
// fixture README says so. `Wire` is a model of the *fields* only: it reads the
// case and spells them out, and nothing of the pin runs.
//
// `send` is recorded from the pin's own assemblies, and it is the answer to the
// gap `Wire` leaves: Q944 replaced the modelled outbound transport with a real
// one, so the bytes the pin puts on the wire for a `grid_instant_message` call
// are recorded here rather than inferred. `ConvertGridInstantMessageToXMLRPC`
// 678-707 and `doIMSending` 610-647 both run unoverridden, the hashtable goes
// out through the pin's own `XmlRpcRequest` and the pin's own
// `WebUtil.GetNewGlobalHttpClient`, and a listener on the loopback interface
// hears what a far region would have heard. Only the two statements that reach
// for a service the fixture cannot supply are repeated here: 558's call and
// 562's `region_handle`, because `SendGridInstantMessageViaXMLRPCAsync` 489 is
// private and needs `PresenceService` and `GridService` to reach them.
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
using System.Net.Sockets;
using System.Reflection;
using System.Security.Cryptography;
using System.Text;
using System.Text.Json;
using System.Threading;
using System.Xml;
using Nini.Config;
using Nwc.XmlRpc;
using OpenMetaverse;
using OpenSim.Framework;
using OpenSim.Framework.Servers.HttpServer;
using OpenSim.Region.CoreModules.Avatar.InstantMessage;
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

string dialogs = string.Join(",", new[]
{
    ((byte)InstantMessageDialog.MessageFromAgent).ToString(CultureInfo.InvariantCulture),
    ((byte)InstantMessageDialog.MessageFromObject).ToString(CultureInfo.InvariantCulture),
    ((byte)InstantMessageDialog.GodLikeRequestTeleport).ToString(CultureInfo.InvariantCulture),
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

// Three controls run before any case is recorded, and any one failing stops the
// run. The handler's catch-all at 425-429 answers `InstantMessageResponse(false)`
// for a wiring failure exactly as it answers a refusal, and `EventManager` 2136
// -2140 swallows a delegate that throws and carries on, so a harness whose
// subscription never ran, or whose recording client was never reached, would
// still write a digest that reads like a record of the pin. `doIMSending` 610
// has the same shape on the outbound side: its catch at 637-640 turns a client
// that never got as far as the wire into a plain `false`, so a `send` case whose
// transport was broken would answer `success=FALSE` and still write a line.
//
// The first control says the pinned dispatch ran, the pinned subscription ran
// with it, and the recording client heard the packet: dialog 0 over one seated
// root raises once and delivers once. The second says the subscription's switch
// at 146-156 refused a dialog the raise loop still raised on, which is the case
// that tells event dispatch apart from the text-only filter: dialog 3 raises
// once and delivers nothing. The third says the pin's own serializer reached a
// listener, that the listener's reply came back readable, and that the body it
// wrote carries the seventeen members and the one `i4` among them. None of the
// three cases is in `cases.json`; they are written here so that a change to the
// fixture cannot change what the harness has to prove about itself.
string control = Control("delivers", "AA==", 1, 1);
if (control == null)
    control = Control("refuses", "Aw==", 1, 0);
if (control == null)
    control = SendControl();
if (control != null)
{
    Console.Error.WriteLine(control);
    return 1;
}

var canonical = new StringBuilder();
var lines = new List<(string Id, string Line, string Body)>();
foreach (var item in document.RootElement.EnumerateArray())
{
    string id = item.GetProperty("id").GetString();
    string kind = item.GetProperty("kind").GetString();
    Recorded recorded = kind switch
    {
        "wire" => Recorded.Of(Wire(item)),
        "route" => Recorded.Of(Route(item)),
        "send" => Send(item),
        "inbound" => Recorded.Of(Inbound(item)),
        "deliver" => Recorded.Of(Deliver(item)),
        _ => null,
    };
    if (recorded?.Line == null)
    {
        Console.Error.WriteLine("kind " + kind);
        return 1;
    }
    lines.Add((id, recorded.Line, recorded.Body));
    canonical.Append(recorded.Line);
    canonical.Append('\n');
}

string digest = Convert.ToHexString(SHA256.HashData(Encoding.UTF8.GetBytes(canonical.ToString()))).ToLowerInvariant();
// The diff aid the Rust test reads under the same name. Two hashes that differ
// say nothing about which lines moved; the recorded text beside them does.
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
// The sample carries every `inbound`, `deliver` and `send` case, whose lines are
// the observations, and eight of the sixteen `route` ones with both `wire` ones.
// The split is asserted and not left to the digest:
// `crates/ferroan-region/tests/instant_message_fixtures.rs` requires every kind
// the recorder knows to appear and no `inbound`, `deliver` or `send` case to be
// missing, so a kind cannot be added to the cases without its bytes being
// recorded beside the digest. Which eight `route` cases the sample leaves out is
// not claimed here, because the fixture does not say so either; the sixteen lines
// are all under the digest and `FERROAN_IM_CANONICAL` writes them out.
var literalIds = new HashSet<string>
{
    "object-wire", "bits-wire", "zero-agent", "muted", "root-before-child",
    "grid-ok", "grid-retry", "cache-stays", "no-scene", "handler-object",
    "send-agent", "send-key", "send-group", "send-dialog0", "send-god",
    "send-escape",
    "in-local", "in-numbers", "in-missing", "in-key", "in-god", "in-loopback",
    "in-mapped", "in-script", "in-250", "in-unhandled", "in-deleted", "in-bad",
    "in-empty-scenes",
    "del-agent", "del-object", "del-typing", "del-stop-typing", "del-busy",
    "del-invitation", "del-session", "del-twice", "del-child-only",
    "del-god-trusted", "del-teleport-untrusted",
};
var literalCases = new List<object>();
foreach (var row in lines)
{
    if (!literalIds.Contains(row.Id))
        continue;
    var literal = new Dictionary<string, string> { ["id"] = row.Id, ["line"] = row.Line };
    // The `send` rows carry the request body the pin actually wrote, which is
    // the piece of evidence a canonical member table stands in for: the table
    // says what the members were, the body says what the serializer made of
    // them. It is the one recorded string whose member order is not reproducible
    // across runs, because `XmlRpcRequest` enumerates a `Hashtable` and .NET
    // randomizes string hashes per process; the digest is over the table and not
    // over the body for that reason, and the fixture README says so.
    if (row.Body != null)
        literal["body"] = row.Body;
    literalCases.Add(literal);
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

/// One `send` case, recorded from the pin's own assemblies.
///
/// `ConvertGridInstantMessageToXMLRPC` 678-707 builds the hashtable and
/// `doIMSending` 610-647 serializes it, sends it and reads the reply, and
/// neither is overridden: the whole point is that the pin's own body ran. What
/// the fixture supplies is the far end. `SendWire` listens on the loopback
/// interface and answers with a `success` of `TRUE` written by the same library
/// that reads it, and `GridRegion.ServerURI` — whose setter appends the `/` the
/// pin's own regions carry (`IGridService.cs` 162-178) — names it, so 618's
/// `GetNewGlobalHttpClient(10000)` and 619's `GridReq.Send` are the pin's and
/// not a substitute.
///
/// The line carries the method name, the raw body's length and every member as
/// `name/type/text` sorted by name. Sorted, and not in the order the pin wrote
/// them: `XmlRpcRequest` enumerates a `Hashtable`, .NET randomizes string hashes
/// per process, and two runs of this same fixture can therefore write the same
/// seventeen members in two different orders. The raw body is recorded beside
/// the line in `literals.json` instead, where its order is evidence and not a
/// key.
static Recorded Send(JsonElement item)
{
    string id = item.GetProperty("id").GetString();
    // The message key reaches `m_MessageKey` through the pin's own `Initialise`
    // 70-88 and not by assignment, because 82's read of `[Messaging] MessageKey`
    // is the branch 704-705's `message_key` member rests on.
    var transfer = new FixtureTransfer();
    transfer.Initialise(ConfigOf(item));
    Hashtable table = transfer.Convert(Outbound(item));
    // 562's statement, repeated because 558-563 sit behind `PresenceService` and
    // `GridService` and the private 489 that reaches them. The assignment boxes
    // an `int`, and that is what decides this member's wire type: the pin's
    // serializer writes an `int` as `<i4>` and a `string` as `<string>`, so this
    // one member of the seventeen is not text and a receiver that reads it as
    // text reads nothing.
    table["region_handle"] = 0;
    using var wire = new SendWire();
    var reginfo = new OpenSim.Services.Interfaces.GridRegion { ServerURI = wire.Url };
    bool success = transfer.SendTo(reginfo, table);
    // The reply has arrived by the time 619 returns, so the wait is for the
    // listener thread's writes to the main thread and not for the request.
    wire.Seen.Wait(TimeSpan.FromSeconds(30));
    if (wire.Hits != 1 || !success)
    {
        Console.Error.WriteLine("send " + id + ": doIMSending put " + Count(wire.Hits)
            + " request(s) on the wire and answered success=" + (success ? "TRUE" : "FALSE"));
        return null;
    }
    SentBody sent = ReadSent(wire.Body);
    sent.Members.Sort((left, right) => string.CompareOrdinal(left.Name, right.Name));
    var pairs = new List<string>();
    foreach ((string name, string type, string text) in sent.Members)
        pairs.Add(Esc(name) + "/" + Esc(type) + "/" + Esc(text));
    return new Recorded
    {
        Line = "SEND " + id
            + " method=" + sent.Method
            + " bytes=" + Count(wire.Body.Length)
            + " table=" + string.Join(";", pairs),
        Body = Encoding.UTF8.GetString(wire.Body),
    };
}

/// The third control: the pin's own serializer, the pin's own client, a listener
/// that answers what a far region answers. Written here and not read from the
/// fixture, for the reason `Canary` is.
///
/// It says four things a `send` case cannot say on its own. That exactly one
/// request reached the wire, which is what 637-640's catch would otherwise turn
/// into a plain `false` and a line that reads like a refusal. That the reply came
/// back readable as a hashtable with a `success` of `TRUE`, which is 620-635's
/// whole test. That the method name is the one the Rust side names. And that the
/// body carries seventeen members with `region_handle` the one `<i4>` among
/// them, which is the member set 678-707 and 562 together produce and the only
/// place that count is written down.
static string SendControl()
{
    using JsonDocument canary = JsonDocument.Parse("{}");
    var transfer = new FixtureTransfer();
    transfer.Initialise(ConfigOf(canary.RootElement));
    var im = new GridInstantMessage
    {
        fromAgentID = Guid.Parse("aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa"),
        toAgentID = Guid.Parse("bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb"),
        fromAgentName = "A",
        imSessionID = Guid.Parse("cccccccc-cccc-cccc-cccc-cccccccccccc"),
        timestamp = 12,
        ParentEstateID = 4,
        dialog = 19,
        fromGroup = false,
        message = "hi",
        offline = 1,
        Position = new Vector3(1f, -1f, 1.5f),
        RegionID = Guid.Parse("dddddddd-dddd-dddd-dddd-dddddddddddd"),
        binaryBucket = new byte[] { 7 },
    };
    Hashtable table = transfer.Convert(im);
    table["region_handle"] = 0;
    using var wire = new SendWire();
    var reginfo = new OpenSim.Services.Interfaces.GridRegion { ServerURI = wire.Url };
    bool success = transfer.SendTo(reginfo, table);
    wire.Seen.Wait(TimeSpan.FromSeconds(30));
    if (wire.Hits != 1)
        return "control 'sends' put " + Count(wire.Hits) + " requests on the wire, want 1";
    if (!success)
        return "control 'sends' answered success=FALSE";
    SentBody sent = ReadSent(wire.Body);
    if (sent.Method != "grid_instant_message")
        return "control 'sends' called " + sent.Method;
    if (sent.Members.Count != 17)
        return "control 'sends' wrote " + Count(sent.Members.Count) + " members, want 17";
    foreach ((string name, string type, string text) in sent.Members)
    {
        if (name != "region_handle")
        {
            if (type != "string")
                return "control 'sends' wrote " + name + " as " + type + ", want string";
            continue;
        }
        if (type != "i4" || text != "0")
            return "control 'sends' wrote region_handle as " + type + "/" + text + ", want i4/0";
    }
    return null;
}

/// The message the case describes, spelled onto the pin's own type. The field
/// names are `Wire`'s, so the two kinds read alike and a reader putting the two
/// lines side by side is putting the same message side by side.
static GridInstantMessage Outbound(JsonElement item)
{
    var im = new GridInstantMessage
    {
        fromAgentID = Guid.Parse(item.GetProperty("from").GetString()),
        toAgentID = Guid.Parse(item.GetProperty("to").GetString()),
        fromAgentName = item.GetProperty("name").GetString(),
        imSessionID = Guid.Parse(item.GetProperty("session").GetString()),
        timestamp = item.GetProperty("timestamp").GetUInt32(),
        ParentEstateID = item.GetProperty("estate").GetUInt32(),
        dialog = item.GetProperty("dialog").GetByte(),
        offline = item.GetProperty("offline").GetByte(),
        fromGroup = item.GetProperty("from_group").GetBoolean(),
        RegionID = Guid.Parse(item.GetProperty("region").GetString()),
        message = item.GetProperty("message").GetString(),
        binaryBucket = Bytes(item.GetProperty("bucket")),
    };
    if (item.TryGetProperty("position_bits", out var bits) && bits.ValueKind == JsonValueKind.Array)
    {
        im.Position = new Vector3(
            BitConverter.UInt32BitsToSingle(bits[0].GetUInt32()),
            BitConverter.UInt32BitsToSingle(bits[1].GetUInt32()),
            BitConverter.UInt32BitsToSingle(bits[2].GetUInt32()));
    }
    else
    {
        var position = item.GetProperty("position");
        im.Position = new Vector3(
            (float)position[0].GetDouble(),
            (float)position[1].GetDouble(),
            (float)position[2].GetDouble());
    }
    return im;
}

/// The bytes read back into `(member, type, text)` triples, which is what the
/// digest's table is built from and what the Rust replay parses its own
/// encoder's output into.
///
/// The type is the element's own name as it came off the wire and not a CLR type
/// name, because the element name is the thing being compared: `XmlValue::Int`
/// answers `System.Int32`, and a table of CLR names would agree with a serializer
/// that wrote `<int>` where the pin wrote `<i4>` and so would never tell anyone.
static SentBody ReadSent(byte[] body)
{
    var document = new XmlDocument { XmlResolver = null };
    document.LoadXml(Encoding.UTF8.GetString(body));
    XmlElement call = document.DocumentElement;
    var sent = new SentBody { Method = call["methodName"].InnerText };
    XmlElement members = call["params"]["param"]["value"]["struct"];
    foreach (XmlElement member in members.SelectNodes("member"))
    {
        XmlElement value = member["value"];
        XmlElement typed = null;
        foreach (XmlNode node in value.ChildNodes)
        {
            if (node is XmlElement element)
            {
                typed = element;
                break;
            }
        }
        if (typed == null)
            throw new InvalidOperationException(
                "member " + member["name"].InnerText + " carries no typed value");
        sent.Members.Add((member["name"].InnerText, typed.Name, typed.InnerText));
    }
    return sent;
}

/// The canonical table's one escape. A member's text is whatever the message
/// carried, so it can hold the separator, the field separator, a backslash or a
/// line break, and the table has to be readable by a person and reproducible by
/// a program. `crates/ferroan-region/tests/instant_message_fixtures.rs` spells
/// the same six the same way; the two have to agree or the digest cannot match.
static string Esc(string text)
{
    var escaped = new StringBuilder(text.Length);
    foreach (char c in text)
    {
        switch (c)
        {
            case '\\':
                escaped.Append("\\\\");
                break;
            case ';':
                escaped.Append("\\s");
                break;
            case '/':
                escaped.Append("\\p");
                break;
            case '\n':
                escaped.Append("\\n");
                break;
            case '\r':
                escaped.Append("\\r");
                break;
            case '\t':
                escaped.Append("\\t");
                break;
            default:
                escaped.Append(c);
                break;
        }
    }
    return escaped.ToString();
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
/// 177. Recorded, not forwarded: nothing else in the process is a client.
static object Record(Run run, object[] args)
{
    run.Sent.Add((GridInstantMessage)args[0]);
    return null;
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

/// One recorded line, and for the `send` kind the raw request body beside it.
/// The body is not part of the digest line: its member order is the pin's
/// `Hashtable` order, which .NET randomizes per process, and a digest over it
/// would be a different hash on every run.
sealed class Recorded
{
    public string Line;
    public string Body;

    public static Recorded Of(string line) => new() { Line = line };
}

/// What the pin wrote, read back: the method name and every member of the one
/// struct the call carries.
sealed class SentBody
{
    public string Method;
    public readonly List<(string Name, string Type, string Text)> Members = new();
}

/// The far end the pin dials: one `HttpListener` on the loopback interface, whose
/// port is chosen by binding zero and letting the operating system name it.
///
/// The reply is written by the same library that reads it — `XmlRpcResponse`
/// serialised through `Nwc.XmlRpc` — and not by hand, so a reply the pin's own
/// deserializer would refuse cannot be mistaken for one it accepted. `Seen` is
/// set after the body is stored and before the reply is written, which is the
/// handoff that makes the two fields safe to read on the main thread.
sealed class SendWire : IDisposable
{
    private readonly HttpListener listener = new();
    private readonly ManualResetEventSlim seen = new();

    public string Url { get; }
    public byte[] Body;
    public int Hits;
    public ManualResetEventSlim Seen => seen;

    public SendWire()
    {
        Url = "http://127.0.0.1:" + FreePort().ToString(CultureInfo.InvariantCulture) + "/";
        listener.Prefixes.Add(Url);
        listener.Start();
        var thread = new Thread(Loop) { IsBackground = true };
        thread.Start();
    }

    void Loop()
    {
        while (listener.IsListening)
        {
            HttpListenerContext context;
            try
            {
                context = listener.GetContext();
            }
            catch (Exception)
            {
                // `Dispose` closes the listener under a blocked `GetContext`, and
                // that is the end of the run's last request rather than an error.
                return;
            }
            using (var memory = new MemoryStream())
            {
                context.Request.InputStream.CopyTo(memory);
                Body = memory.ToArray();
            }
            Hits++;
            seen.Set();
            byte[] reply = Encoding.UTF8.GetBytes(Reply());
            context.Response.ContentType = "text/xml";
            context.Response.ContentLength64 = reply.Length;
            context.Response.OutputStream.Write(reply, 0, reply.Length);
            context.Response.Close();
        }
    }

    static string Reply()
    {
        var table = new Hashtable();
        table["success"] = "TRUE";
        return new XmlRpcResponse { Value = table }.ToString();
    }

    /// A free loopback port, found by binding zero and giving the socket back.
    /// The window between the probe and the listener's own bind is why the probe
    /// tries the bind itself and why the caller's listener is started once, not
    /// why a bind can never fail: six attempts is a great many for a machine with
    /// one process on it, and a seventh failure is worth stopping the run over.
    static int FreePort()
    {
        for (int attempt = 0; ; attempt++)
        {
            var probe = new TcpListener(IPAddress.Loopback, 0);
            probe.Start();
            int port = ((IPEndPoint)probe.LocalEndpoint).Port;
            probe.Stop();
            try
            {
                var trial = new HttpListener();
                trial.Prefixes.Add("http://127.0.0.1:" + port.ToString(CultureInfo.InvariantCulture) + "/");
                trial.Start();
                trial.Close();
                return port;
            }
            catch (Exception) when (attempt < 5)
            {
                // Another process took it in the window; ask again.
            }
        }
    }

    public void Dispose()
    {
        listener.Close();
        seen.Dispose();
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
///
/// `ConvertGridInstantMessageToXMLRPC` 678 and `doIMSending` 610 are exposed the
/// same way and overridden by nothing, which is what makes `send` a recording of
/// the pin rather than a restatement of it: the hashtable is the pin's, the
/// serialization is the pin's library's, and the reply test at 620-635 is the
/// pin's. The one thing a subclass cannot reach is 558-563, because
/// `SendGridInstantMessageViaXMLRPCAsync` 489 is private and needs a presence
/// service and a grid service to get there, so `Send` repeats those two
/// statements and says so.
sealed class FixtureTransfer : MessageTransferModule
{
    public XmlRpcResponse Accept(XmlRpcRequest request, IPEndPoint remote)
        => processXMLRPCGridInstantMessage(request, remote);

    public Hashtable Convert(GridInstantMessage msg)
        => ConvertGridInstantMessageToXMLRPC(msg);

    // Named in full because `OpenMetaverse` carries a `GridRegion` of its own and
    // both namespaces are imported here; the parameter type has to be the one
    // 610's declaration names or this is an overload and not an exposure.
    public bool SendTo(OpenSim.Services.Interfaces.GridRegion reginfo, Hashtable xmlrpcdata)
        => doIMSending(reginfo, xmlrpcdata);
}

/// Everything one run observed. `Bound` and `Unbound` are the message the raise
/// loop carried and the one 412-422 raised; both are null when the handler
/// returned before 379-400 or threw on the way out of it.
sealed class Run
{
    public bool Success;
    public int Raises;
    public int Unhandled;
    public readonly List<GridInstantMessage> Sent = new();
    public readonly List<int> Scenes = new();
    public readonly List<int> UnhandledScenes = new();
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
