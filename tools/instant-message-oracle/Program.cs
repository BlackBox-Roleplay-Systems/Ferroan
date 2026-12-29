// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

using System.Globalization;
using System.Net;
using System.Net.Sockets;
using System.Security.Cryptography;
using System.Text;
using System.Text.Json;
using OpenMetaverse;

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

var culture = CultureInfo.GetCultureInfo("en-US");
CultureInfo.CurrentCulture = culture;
CultureInfo.CurrentUICulture = culture;
string dialogs = string.Join(",", new[]
{
    ((byte)InstantMessageDialog.MessageFromAgent).ToString(CultureInfo.InvariantCulture),
    ((byte)InstantMessageDialog.MessageFromObject).ToString(CultureInfo.InvariantCulture),
    ((byte)InstantMessageDialog.GodLikeRequestTeleport).ToString(CultureInfo.InvariantCulture),
});
// The five dialogs `InstantMessageModule.OnInstantMessage` (146-156 at Pin10)
// passes to the transfer module and the `default: return;` refuses. Q868's
// inbound handler copies the list, so the bytes it depends on are recorded
// beside the three the cases exercise, and `Deliver` below reads the same array
// rather than a second copy of it.
byte[] passedDialogs =
{
    (byte)InstantMessageDialog.MessageFromAgent,
    (byte)InstantMessageDialog.StartTyping,
    (byte)InstantMessageDialog.StopTyping,
    (byte)InstantMessageDialog.BusyAutoResponse,
    (byte)InstantMessageDialog.MessageFromObject,
};
var filterParts = new List<string>();
foreach (byte value in passedDialogs)
    filterParts.Add(value.ToString(CultureInfo.InvariantCulture));
string filter = string.Join(",", filterParts);

JsonDocument document;
try
{
    document = JsonDocument.Parse(File.ReadAllText(args[0]));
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
        "deliver" => Deliver(item, passedDialogs),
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
var digestJson = new Dictionary<string, object>
{
    ["runtime"] = "10.0.14",
    ["pin"] = "41f18f983bb2bfc82e033fed410d361ba57d5aa4",
    ["culture"] = "en-US",
    ["cases"] = lines.Count,
    ["dialogs"] = dialogs,
    ["filter"] = filter,
    ["digest"] = digest,
};
var literalIds = new HashSet<string>
{
    "object-wire", "bits-wire", "zero-agent", "muted", "root-before-child",
    "grid-ok", "grid-retry", "cache-stays", "no-scene", "handler-object",
    "in-local", "in-numbers", "in-god", "in-loopback", "in-mapped", "in-script", "in-unhandled",
    "in-deleted", "in-bad", "in-empty-scenes",
    "del-agent", "del-object", "del-typing", "del-stop-typing", "del-busy",
    "del-invitation", "del-session", "del-twice", "del-child-only",
    "del-god-trusted", "del-teleport-untrusted",
};
var literalCases = new List<object>();
foreach (var row in lines)
{
    if (literalIds.Contains(row.Id))
        literalCases.Add(new Dictionary<string, string> { ["id"] = row.Id, ["line"] = row.Line });
}
var literalJson = new Dictionary<string, object> { ["cases"] = literalCases };
var options = new JsonSerializerOptions { WriteIndented = true };
File.WriteAllText(args[1], JsonSerializer.Serialize(digestJson, options) + "\n");
File.WriteAllText(args[2], JsonSerializer.Serialize(literalJson, options) + "\n");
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

static string Inbound(JsonElement item)
{
    var world = World.Read(item);
    var report = world.Accept(item);
    return "IN " + item.GetProperty("id").GetString()
        + " success=" + (report.Success ? "TRUE" : "FALSE")
        + " stop=" + report.Stop
        + " delivery=" + report.Delivery
        + " scenes=" + report.Scenes
        + " pos=" + report.PosX + "," + report.PosY + "," + report.PosZ
        + " dialog=" + report.Dialog.ToString(CultureInfo.InvariantCulture)
        + " offline=" + report.Offline.ToString(CultureInfo.InvariantCulture)
        + " timestamp=" + report.Timestamp.ToString(CultureInfo.InvariantCulture)
        + " estate=" + report.Estate.ToString(CultureInfo.InvariantCulture)
        + " group=" + (report.FromGroup ? "TRUE" : "FALSE")
        + " from=" + report.From
        + " to=" + report.To
        + " message=" + report.MessageLength.ToString(CultureInfo.InvariantCulture)
        + " bucket=" + report.BucketLength.ToString(CultureInfo.InvariantCulture);
}

// `InstantMessageModule.OnInstantMessage` (141-190 at Pin10) reached the way
// the grid transport reaches it: `OnGridInstantMessage` (196-204) calls it with
// a null client, so the `im.offline = 0` edit at 158-161 does not run and the
// failure callback at 164-188 returns at 166 without sending a
// `BusyAutoResponse` back. The raise count is the transfer module's loop at
// 402-411, which carries no `break`.
//
// The clock at 162-163 is not recorded: `stamp` says whether that branch ran and
// otherwise carries the value the message holds, so the digest pins the branch
// and not the second it ran in.
static string Deliver(JsonElement item, byte[] passedDialogs)
{
    var world = World.Read(item);
    var report = world.Accept(item);
    // A stop before the object is built leaves the report a shell: the pin's
    // catch at 425-429 returns `InstantMessageResponse(false)` and nothing of
    // the message is observable, so the line says `-` and not a zero that was
    // never parsed.
    bool parsed = report.Stop == "done";
    bool passed = false;
    string stamp = "-";
    if (parsed)
    {
        stamp = report.Timestamp.ToString(CultureInfo.InvariantCulture);
        // The switch at 146-156 belongs to `OnInstantMessage`, which the grid
        // transport reaches only through a scene that raised it (402-411). With
        // no raise there is no call, so the filter did not run and its answer is
        // `none` whatever the dialog was.
        if (report.Raises != 0)
        {
            foreach (byte allowed in passedDialogs)
            {
                if (allowed == report.Dialog)
                {
                    passed = true;
                    break;
                }
            }
            if (passed && report.Timestamp == 0)
            {
                // `Util.UnixTimeSinceEpoch()` at 163. The second is not recorded.
                stamp = "filled";
            }
        }
    }
    return "DEL " + item.GetProperty("id").GetString()
        + " raise=" + report.Raises.ToString(CultureInfo.InvariantCulture)
        + " filter=" + (passed ? "pass" : "none")
        + " dialog=" + (parsed ? report.Dialog.ToString(CultureInfo.InvariantCulture) : "-")
        + " offline=" + (parsed ? report.Offline.ToString(CultureInfo.InvariantCulture) : "-")
        + " stamp=" + stamp
        + " to=" + (parsed ? report.To : "-");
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

sealed class World
{
    public string MessageKey = "";
    public bool ToRootOnly;
    public bool Handler;
    public List<List<Agent>> Scenes = new();
    public List<List<string>> Pages = new();
    public HashSet<string> Regions = new();
    public HashSet<string> SendOk = new();
    public Dictionary<string, string> Cache = new();
    public HashSet<string> Trusted = new();
    public string CallerAddress;
    public bool HasCaller;
    public bool Script;

    public static string ParseUuid(string text)
    {
        if (UUID.TryParse(text, out UUID id))
            return id.ToString();
        return UUID.Zero.ToString();
    }

    public static uint ToUInt(string text)
    {
        try
        {
            return (uint)Convert.ToInt32(text);
        }
        catch (ArgumentException)
        {
        }
        catch (FormatException)
        {
        }
        catch (OverflowException)
        {
        }
        return 0;
    }

    public static string Position(string text)
    {
        float value = 0;
        try
        {
            value = (uint)Convert.ToInt32(text);
        }
        catch (ArgumentException)
        {
        }
        catch (FormatException)
        {
        }
        catch (OverflowException)
        {
        }
        return value.ToString();
    }

    public static byte OneByte(string text)
    {
        if (string.IsNullOrEmpty(text))
            return 0;
        byte[] bytes = Convert.FromBase64String(text);
        if (bytes.Length == 0)
            throw new FormatException("empty");
        return bytes[0];
    }

    public static World Read(JsonElement item)
    {
        var world = new World();
        if (item.TryGetProperty("message_key", out var key) && key.ValueKind == JsonValueKind.String)
            world.MessageKey = key.GetString() ?? "";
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
        if (item.TryGetProperty("trusted", out var trusted) && trusted.ValueKind == JsonValueKind.Array)
        {
            foreach (var entry in trusted.EnumerateArray())
                world.Trusted.Add(entry.GetString());
        }
        if (item.TryGetProperty("caller", out var caller) && caller.ValueKind == JsonValueKind.Object)
        {
            world.HasCaller = true;
            world.CallerAddress = caller.GetProperty("address").GetString();
            world.Script = caller.GetProperty("script").GetBoolean();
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

    public InboundReport Accept(JsonElement item)
    {
        JsonElement fields = item.TryGetProperty("fields", out var found) ? found : default;
        if (!Required(fields))
            return InboundReport.Failed("missing");
        if (MessageKey.Length != 0)
        {
            if (!fields.TryGetProperty("message_key", out var key) || key.ValueKind != JsonValueKind.String || key.GetString() != MessageKey)
                return InboundReport.Failed("key");
        }
        byte dialog;
        try
        {
            dialog = OneByte(StringField(fields, "dialog"));
        }
        catch (FormatException)
        {
            return InboundReport.Failed("parse");
        }
        if (!Authorize(dialog))
            return InboundReport.Failed("privilege");
        byte offline;
        byte[] bucket;
        try
        {
            offline = OneByte(StringField(fields, "offline"));
            bucket = DecodeBucket(StringField(fields, "binary_bucket"));
        }
        catch (FormatException)
        {
            return InboundReport.Failed("parse");
        }
        string message = NullMessage(fields) ? "" : StringField(fields, "message");
        string to = ParseUuid(StringField(fields, "to_agent_id"));
        var report = new InboundReport
        {
            Success = false,
            Stop = "done",
            Delivery = "none",
            Scenes = "-",
            Dialog = dialog,
            Offline = offline,
            Timestamp = ToUInt(StringField(fields, "timestamp")),
            Estate = ToUInt(StringField(fields, "parent_estate_id")),
            FromGroup = StringField(fields, "from_group") == "TRUE",
            From = ParseUuid(StringField(fields, "from_agent_id")),
            To = to,
            PosX = Position(StringField(fields, "position_x")),
            PosY = Position(StringField(fields, "position_y")),
            PosZ = Position(StringField(fields, "position_z")),
            MessageLength = message.Length,
            BucketLength = bucket.Length,
        };
        var hits = new List<int>();
        for (int index = 0; index < Scenes.Count; index++)
        {
            foreach (var agent in Scenes[index])
            {
                if (agent.Id == to && !agent.Child)
                {
                    hits.Add(index);
                    report.Success = true;
                    break;
                }
            }
        }
        if (report.Success)
        {
            report.Delivery = "local";
            report.Scenes = string.Join(",", hits);
            // The loop at 402-411 raises once per hit and carries no `break`.
            report.Raises = hits.Count;
            return report;
        }
        if (Scenes.Count == 0)
            return InboundReport.Failed("parse");
        report.Delivery = "unhandled";
        report.Scenes = "0";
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

    bool Authorize(byte dialog)
    {
        if (dialog != 250 && dialog != 25)
            return true;
        if (!HasCaller || Script || !IPAddress.TryParse(CallerAddress, out IPAddress address))
            return false;
        address = Normalize(address);
        if (IPAddress.IsLoopback(address))
            return true;
        foreach (string entry in Trusted)
        {
            if (IPAddress.TryParse(entry, out IPAddress trusted) && Normalize(trusted).Equals(address))
                return true;
        }
        return false;
    }

    static IPAddress Normalize(IPAddress address)
    {
        if (address.IsIPv4MappedToIPv6)
            return address.MapToIPv4();
        if (address.AddressFamily == AddressFamily.InterNetworkV6 && address.ScopeId != 0)
            return new IPAddress(address.GetAddressBytes());
        return address;
    }

    static void AddSet(JsonElement item, string name, HashSet<string> into)
    {
        if (item.TryGetProperty(name, out var value) && value.ValueKind == JsonValueKind.Array)
        {
            foreach (var entry in value.EnumerateArray())
                into.Add(ParseUuid(entry.GetString()));
        }
    }

    static bool Required(JsonElement fields)
    {
        if (fields.ValueKind != JsonValueKind.Object)
            return false;
        string[] names =
        {
            "from_agent_id", "to_agent_id", "im_session_id", "timestamp", "from_agent_name",
            "dialog", "from_group", "offline", "parent_estate_id", "position_x", "position_y",
            "position_z", "region_id", "binary_bucket",
        };
        foreach (string name in names)
        {
            if (!fields.TryGetProperty(name, out _))
                return false;
        }
        return fields.TryGetProperty("message", out _);
    }

    static string StringField(JsonElement fields, string name)
    {
        if (!fields.TryGetProperty(name, out var value) || value.ValueKind == JsonValueKind.Null)
            return "";
        return value.GetString() ?? "";
    }

    static bool NullMessage(JsonElement fields)
    {
        return fields.TryGetProperty("message", out var value) && value.ValueKind == JsonValueKind.Null;
    }

    static byte[] DecodeBucket(string text)
    {
        if (string.IsNullOrEmpty(text))
            return Array.Empty<byte>();
        return Convert.FromBase64String(text);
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

sealed class InboundReport
{
    public bool Success;
    public string Stop;
    public string Delivery;
    public string Scenes;
    public byte Dialog;
    public byte Offline;
    public uint Timestamp;
    public uint Estate;
    public bool FromGroup;
    public string From;
    public string To;
    public string PosX;
    public string PosY;
    public string PosZ;
    public int MessageLength;
    public int BucketLength;
    public int Raises;

    public static InboundReport Failed(string stop)
    {
        return new InboundReport
        {
            Stop = stop,
            Delivery = "none",
            Scenes = "-",
            From = UUID.Zero.ToString(),
            To = UUID.Zero.ToString(),
            PosX = "0",
            PosY = "0",
            PosZ = "0",
        };
    }
}
