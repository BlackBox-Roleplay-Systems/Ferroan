// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// Q885 (row P5.47d): what the pin answers when a viewer opens a bot's profile.
//
// The handler under test is the pinned one. `UserProfileModule.RequestAvatarProperties`
// (UserProfileModule.cs 1629) runs over a presence graph built here, its NPC arm
// (1647-1655) reads the bot's own three fields off the `INPC` the presence controls,
// and the two replies go out through the pinned client stack: the `LLClientView` the
// handler is handed is a real one, and `SendAvatarProperties` (LLClientView.cs
// 3380-3397) and `SendAvatarInterestsReply` (13422-13436) are the pin's own methods,
// so the packets recorded here are the ones the pin builds and not a reading of
// them. The about text goes through the pinned `NPCAvatar` and so through
// `profileAbout`'s setter (NPCAvatar.cs 101-111), the 255-code-unit cut, and through
// `Util.StringToBytes1024` and `Util.StringToBytes256` (Util.cs 2913, 2880) on the
// way into the packet.
//
// Nothing the arm reads is doubled. `ScenePresence.IsNPC`, `IsChildAgent` and
// `ControllingClient`, `SceneGraph`'s presence map and `UserProfileModule.Scene` are
// the pin's own members, reached the way `tools/region-write-oracle` reaches
// `LLClientView.ViewerFlags` (Program.cs 1817-1846): an instance made without its
// constructor — which needs a socket, a scene and a circuit code none of this reads —
// and the one member the path reads set on it. `SetField` reads every value back, so
// a field that has moved fails here and names itself rather than a scenario later.
// The one seam is the last call the send path makes: `LLUDPServer.SendPacket`
// (LLUDPServer.cs 687) is `virtual`, and the override keeps the packet instead of
// writing it to a socket. The packets are then serialised with the pinned
// OpenMetaverse's own `Packet.ToBytes` and `Helpers.ZeroEncode`, the two calls
// `SendPacket` (706) and `SendPacketData` (763-794) reach, as
// `tools/access-list-oracle` does (Program.cs 1961-1963).
//
// `born` measures the one field whose value is a formatted instant rather than a
// stored string: `NPCModule.cs` 179 takes `DateTime.UtcNow.ToString()` under the
// culture the region installs and 232 stores it on the avatar, so the text is en-US
// on .NET 10. Six fixed instants are recorded with the bytes `StringToBytes256`
// makes of each. `cuts` measures the two widths the sender applies, so a reader can
// see which of them binds on the arm's longest text.
//
// The four bot cases are the ones the row names: a bot with text and a picture, a bot
// with neither, a bot whose text runs past the setter's cut, and the same with text
// wider than one byte a code unit. Four controls sit beside them — the zero id, a
// child presence, a presence that is not an NPC and no presence at all — and each
// records what the arm sent and what it threw, which is what tells the NPC arm apart
// from the four ways of not reaching it. The four fall-throughs reach the profile
// cache and then the user-management module, which this run has not initialised, so
// each records the exception and the fact that nothing went out before it.

using System.Globalization;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using OpenMetaverse;
using OpenMetaverse.Packets;
using OpenSim.Framework;
using OpenSim.Region.ClientStack.LindenUDP;
using OpenSim.Region.CoreModules.Avatar.UserProfiles;
using OpenSim.Region.Framework.Interfaces;
using OpenSim.Region.Framework.Scenes;
using OpenSim.Region.OptionalModules.World.NPC;

/// <summary>
/// The pinned answer to a viewer's <c>AvatarPropertiesRequest</c> (169) for a bot,
/// measured at Pin10 <c>7dbaf74dd6</c>.
/// </summary>
public static class BotProfileCases
{
    /// <summary>The pin this file measures, recorded in the fixture's header.</summary>
    const string Pin = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

    /// <summary>The viewer that asks. Both replies carry it as <c>AgentData.AgentID</c>.</summary>
    static readonly UUID Viewer = UUID.Parse("00000000-0000-0000-0000-0000000000aa");

    /// <summary>The bot whose profile is opened. Both replies carry it as <c>AgentData.AvatarID</c>.</summary>
    static readonly UUID Bot = UUID.Parse("00000000-0000-0000-0000-0000000000bb");

    /// <summary>The picture a bot with one has.</summary>
    static readonly UUID Picture = UUID.Parse("00000000-0000-0000-0000-0000000000cc");

    /// <summary>The bot's owner: a constructor argument, and nothing the arm reads.</summary>
    static readonly UUID Owner = UUID.Parse("00000000-0000-0000-0000-0000000000dd");

    /// <summary>
    /// The instant <c>NPCModule.cs</c> 179 would have taken for a bot created here:
    /// 2026-12-29T05:22:11Z, which the culture the region installs writes as
    /// <c>12/29/2026 5:22:11</c> plus the narrow no-break space and <c>AM</c> the
    /// fixture records. The instant is a fixed constant so the recording does not
    /// depend on when it runs; the formatting of it does, and that is the point.
    /// </summary>
    const long BornMs = 1_798_521_731_000;

    /// <summary>
    /// The text of the membership the arm passes for every NPC, which the sender puts
    /// in <c>PropertiesData.CharterMember</c> uncut (LLClientView.cs 3389).
    /// </summary>
    const string Membership = "Non Player Character (NPC)";

    /// <summary>One code unit that is two bytes in UTF-8, for the wide-text case.</summary>
    const char Wide = 'é';

    /// <summary>The four cases the row names, then the four controls.</summary>
    public static int Run()
    {
        // The region installs en-US (`ProcessSetupService.cs` 31-35), the way `reads`
        // does, and `Born` is a `DateTime.ToString()` under it.
        CultureInfo.CurrentCulture = new CultureInfo("en-US");
        CultureInfo.CurrentUICulture = new CultureInfo("en-US");

        string born = BornText(BornMs);

        var scenarios = new JsonArray
        {
            Observe("bot-text-and-picture", "Bot of the lane: it gives money and it waves.", Picture, born, Kind.NpcRoot),
            Observe("bot-with-neither", "", UUID.Zero, born, Kind.NpcRoot),
            Observe("bot-text-beyond-the-cut", Repeat('n', 300), Picture, born, Kind.NpcRoot),
            Observe("bot-text-wide-beyond-the-cut", Repeat(Wide, 200) + Repeat('n', 100), Picture, born, Kind.NpcRoot),
            Observe("zero-id", "not answered", Picture, born, Kind.ZeroId),
            Observe("child-presence", "a child is not found", Picture, born, Kind.NpcChild),
            Observe("presence-not-an-npc", "a real user", Picture, born, Kind.User),
            Observe("no-presence", "a bot just removed", Picture, born, Kind.Absent),
        };

        var bornRows = new JsonArray();
        long[] instants = [0L, 43_200_000L, 86_400_000L, 1_700_000_000_000L, 1_709_164_800_000L, BornMs];
        foreach (long instant in instants)
        {
            string text = BornText(instant);
            byte[] cut = Util.StringToBytes256(text.AsSpan());
            bornRows.Add(new JsonObject
            {
                ["unix_ms"] = instant,
                ["text"] = text,
                ["text_hex"] = Hex(Encoding.UTF8.GetBytes(text)),
                ["text_units"] = text.Length,
                ["cut_hex"] = Hex(cut),
                ["cut_len"] = cut.Length,
            });
        }

        var cuts = new JsonArray
        {
            Cut("1024-under-the-width", 1024, Repeat('a', 1023)),
            Cut("1024-at-the-width", 1024, Repeat('a', 1024)),
            Cut("1024-over-the-width", 1024, Repeat('a', 2000)),
            Cut("256-under-the-width", 256, Repeat('a', 254)),
            Cut("256-at-the-width", 256, Repeat('a', 255)),
            Cut("256-over-the-width", 256, Repeat('a', 900)),
            Cut("the-arm-s-longest", 1024, Repeat(Wide, 255)),
        };

        Console.WriteLine(new JsonObject
        {
            ["pin"] = Pin,
            ["culture"] = "en-US",
            ["runtime"] = RuntimeInformation.FrameworkDescription,
            ["openmetaverse"] = "1.2.9",
            ["handler"] = "UserProfileModule.RequestAvatarProperties (UserProfileModule.cs 1629)",
            ["npc_arm"] = "UserProfileModule.cs 1647-1655",
            ["find_presence"] = "UserProfileModule.cs 1957-1964 (GetScenePresence, then !IsChildAgent)",
            ["senders"] = new JsonArray
            {
                "LLClientView.SendAvatarProperties (LLClientView.cs 3380-3397)",
                "LLClientView.SendAvatarInterestsReply (LLClientView.cs 13422-13436)",
            },
            ["npc_avatar"] = "NPCAvatar.cs 101-111 (profileAbout), 113-117 (profileImage), 631-635 (Born)",
            ["npc_born_taken_at"] = "NPCModule.cs 179 (DateTime.UtcNow.ToString()), 232 (the assignment)",
            ["membership_literal"] = Membership,
            ["viewer"] = Lower(Viewer),
            ["bot"] = Lower(Bot),
            ["picture"] = Lower(Picture),
            ["born_ms"] = BornMs,
            ["scenarios"] = scenarios,
            ["born"] = bornRows,
            ["cuts"] = cuts,
        }.ToJsonString(new JsonSerializerOptions { WriteIndented = true }));

        return 0;
    }

    /// <summary>What a presence can be, which is what the arm's guard reads.</summary>
    enum Kind
    {
        /// <summary>A root NPC: found by the graph, and an NPC, so the arm answers.</summary>
        NpcRoot,

        /// <summary>A child NPC: in the graph and refused by <c>!p.IsChildAgent</c>.</summary>
        NpcChild,

        /// <summary>A presence that is not an NPC: found, and the arm falls through.</summary>
        User,

        /// <summary>No presence at all: <c>GetScenePresence</c> answers null.</summary>
        Absent,

        /// <summary>The zero id: the arm answers before it looks for a presence.</summary>
        ZeroId,
    }

    /// <summary>
    /// One scenario, run end to end through the pinned module, the pinned presence
    /// graph and the pinned client stack, with the packets it put on the wire read
    /// back off the capture.
    /// </summary>
    static JsonObject Observe(string name, string about, UUID image, string born, Kind kind)
    {
        UUID target = kind == Kind.ZeroId ? UUID.Zero : Bot;

        // The presence, made without its constructor: the real one needs a scene, a
        // circuit code and a physics actor, and the arm reads `IsNPC`, `IsChildAgent`
        // and `ControllingClient` and nothing else of it.
        ScenePresence presence = null;
        NPCAvatar npc = null;
        if (kind != Kind.Absent)
        {
            presence = (ScenePresence)RuntimeHelpers.GetUninitializedObject(typeof(ScenePresence));
            SetPrivate(presence, "IsNPC", kind is Kind.NpcRoot or Kind.NpcChild);
            presence.IsChildAgent = kind == Kind.NpcChild;
            if (kind is Kind.NpcRoot or Kind.NpcChild)
            {
                npc = new NPCAvatar("Bot", "Avatar", Bot, Vector3.Zero, Owner, true, Scene());
                npc.profileAbout = about;
                npc.profileImage = image;
                npc.Born = born;
                presence.ControllingClient = npc;
            }
        }

        // The graph the scene answers from: `GetScenePresence` (Scene.cs 5725) is one
        // indexed lookup behind a reader-writer lock, and both of its fields are
        // assigned in the constructor this skips. The map holds the bot in every case
        // but the absent one, so the zero-id control is stopped by the early return
        // and not by an empty graph.
        var graph = (SceneGraph)RuntimeHelpers.GetUninitializedObject(typeof(SceneGraph));
        SetField(graph, "m_scenePresencesLock", new ReaderWriterLockSlim());
        var map = new Dictionary<UUID, ScenePresence>();
        if (presence is not null)
        {
            map[Bot] = presence;
        }

        SetField(graph, "m_scenePresenceMap", map);

        var scene = (Scene)RuntimeHelpers.GetUninitializedObject(typeof(Scene));
        SetField(scene, "m_sceneGraph", graph);

        // The module, with the scene it looks presences up on. `Scene` has a private
        // setter (222-225), the way `LLClientView.ViewerFlags` does.
        var module = new UserProfileModule();
        PropertyInfo sceneProperty = typeof(UserProfileModule).GetProperty("Scene")
            ?? throw new InvalidOperationException("UserProfileModule has no Scene property");
        MethodInfo sceneSetter = sceneProperty.GetSetMethod(nonPublic: true)
            ?? throw new InvalidOperationException("UserProfileModule.Scene has no private setter");
        sceneSetter.Invoke(module, new object[] { scene });

        // The client the handler answers. `m_agentId` is the viewer's, so the (171)
        // and the (172) carry the viewer and not the bot, and `m_udpServer` keeps the
        // packets instead of writing them. `DebugPacketLevel` stays zero, which is
        // what keeps the logging branch off `m_scene` (LLClientView.cs 12939-12968).
        var view = (LLClientView)RuntimeHelpers.GetUninitializedObject(typeof(LLClientView));
        SetField(view, "m_agentId", Viewer);
        Capture.Clear();
        SetField(view, "m_udpServer", RuntimeHelpers.GetUninitializedObject(typeof(Capture)));

        var row = new JsonObject { ["name"] = name, ["presence"] = Name(kind) };
        if (npc is not null)
        {
            row["about_assigned"] = about;
            row["about_assigned_units"] = about.Length;
            row["image_assigned"] = Lower(image);
            row["born_assigned"] = born;
        }

        string threw = null;
        try
        {
            module.RequestAvatarProperties(view, target);
        }
        catch (Exception error)
        {
            threw = error.GetType().Name;
        }

        row["sent"] = Sent(Capture.Sent);
        row["threw"] = threw;
        foreach (Packet packet in Capture.Sent)
        {
            switch (packet)
            {
                case AvatarPropertiesReplyPacket properties:
                    row["properties"] = Properties(properties);
                    break;
                case AvatarInterestsReplyPacket interests:
                    row["interests"] = Interests(interests);
                    break;
                default:
                    row["unexpected"] = packet.Type.ToString();
                    break;
            }
        }

        // What the pinned setter kept, read back through the interface the arm casts
        // to, so the value recorded is the one the arm would have read.
        if (npc is not null && presence.ControllingClient is INPC kept)
        {
            row["about_kept"] = kept.profileAbout;
            row["about_kept_units"] = kept.profileAbout.Length;
            row["about_kept_hex"] = Hex(Encoding.UTF8.GetBytes(kept.profileAbout));
            row["about_kept_bytes"] = Encoding.UTF8.GetByteCount(kept.profileAbout);
            row["image_kept"] = Lower(kept.profileImage);
            row["born_kept"] = kept.Born;
        }

        return row;
    }

    /// <summary>The (171) exactly as <c>SendAvatarProperties</c> (3380-3397) filled it.</summary>
    static JsonObject Properties(AvatarPropertiesReplyPacket packet)
    {
        var row = Wire(packet);
        row["agent_id"] = Lower(packet.AgentData.AgentID);
        row["avatar_id"] = Lower(packet.AgentData.AvatarID);
        row["image_id"] = Lower(packet.PropertiesData.ImageID);
        row["fl_image_id"] = Lower(packet.PropertiesData.FLImageID);
        row["partner_id"] = Lower(packet.PropertiesData.PartnerID);
        row["flags"] = packet.PropertiesData.Flags;
        row["about_text_hex"] = Hex(packet.PropertiesData.AboutText);
        row["fl_about_text_hex"] = Hex(packet.PropertiesData.FLAboutText);
        row["born_on_hex"] = Hex(packet.PropertiesData.BornOn);
        row["profile_url_hex"] = Hex(packet.PropertiesData.ProfileURL);
        row["charter_member_hex"] = Hex(packet.PropertiesData.CharterMember);
        return row;
    }

    /// <summary>The (172) exactly as <c>SendAvatarInterestsReply</c> (13422-13436) filled it.</summary>
    static JsonObject Interests(AvatarInterestsReplyPacket packet)
    {
        var row = Wire(packet);
        row["agent_id"] = Lower(packet.AgentData.AgentID);
        row["avatar_id"] = Lower(packet.AgentData.AvatarID);
        row["want_to_mask"] = packet.PropertiesData.WantToMask;
        row["skills_mask"] = packet.PropertiesData.SkillsMask;
        row["want_to_text_hex"] = Hex(packet.PropertiesData.WantToText);
        row["skills_text_hex"] = Hex(packet.PropertiesData.SkillsText);
        row["languages_text_hex"] = Hex(packet.PropertiesData.LanguagesText);
        return row;
    }

    /// <summary>
    /// The bytes one packet is worth on the wire: the pinned OpenMetaverse's own
    /// <c>ToBytes</c>, then <c>Helpers.ZeroEncode</c> over it, the two calls the send
    /// path makes (<c>LLUDPServer.cs</c> 705 and 763-794). The capture overrides
    /// <c>SendPacket</c> (687-709) and so collects the packet before either call, which
    /// is why the two lengths below are the probe's own serialisation and not one the
    /// final send reported: <c>SendPacketFinal</c> (1077), which 828 inside
    /// <c>SendPacketData</c> reaches, never runs here. The datagram's sequence is
    /// not written here — the send path writes the client's own over it at 1121-1124 —
    /// so this is the body and not the whole datagram.
    /// </summary>
    static JsonObject Wire(Packet packet)
    {
        byte[] plain = packet.ToBytes();
        byte[] buffer = new byte[1400];
        int zero = Helpers.ZeroEncode(plain, plain.Length, buffer);
        return new JsonObject
        {
            ["type"] = packet.Type.ToString(),
            ["zerocoded"] = packet.Header.Zerocoded,
            ["plain_hex"] = Hex(plain),
            ["plain_len"] = plain.Length,
            ["zero_hex"] = Hex(buffer, zero),
            ["zero_len"] = zero,
        };
    }

    /// <summary>The names of the packet types that went out, in the order they did.</summary>
    static JsonArray Sent(List<Packet> sent)
    {
        var names = new JsonArray();
        foreach (Packet packet in sent)
        {
            names.Add(packet.Type switch
            {
                PacketType.AvatarPropertiesReply => "properties",
                PacketType.AvatarInterestsReply => "interests",
                _ => packet.Type.ToString(),
            });
        }

        return names;
    }

    /// <summary>One width, measured: what the cut answers for a text of its own.</summary>
    static JsonObject Cut(string name, int width, string text)
    {
        byte[] bytes = width == 1024
            ? Util.StringToBytes1024(text.AsSpan())
            : Util.StringToBytes256(text.AsSpan());
        // Every row's text is one character repeated, so the row can be rebuilt from
        // its fill and its two counts. The guard is what makes that true rather than
        // assumed: `out_hex` says what came out and nothing about what went in, and
        // the one row whose fill is not ASCII is the row that shows a cut counts units
        // and not bytes.
        if (text.Any(character => character != text[0]))
        {
            throw new InvalidOperationException($"{name} is not one character repeated");
        }
        return new JsonObject
        {
            ["name"] = name,
            ["width"] = width,
            ["fill_hex"] = Hex(Encoding.UTF8.GetBytes(text[..1])),
            ["text_units"] = text.Length,
            ["text_bytes"] = Encoding.UTF8.GetByteCount(text),
            ["out_hex"] = Hex(bytes),
            ["out_len"] = bytes.Length,
        };
    }

    /// <summary>
    /// The text <c>NPCModule.cs</c> 179 stores: <c>DateTime.UtcNow.ToString()</c> for
    /// one instant, under the culture installed above.
    /// </summary>
    static string BornText(long unixMs) =>
        DateTimeOffset.FromUnixTimeMilliseconds(unixMs).UtcDateTime.ToString();

    /// <summary>
    /// The scene the avatar is constructed over. The second constructor (NPCAvatar.cs
    /// 88-98) stores it and dereferences nothing; the first (74-85) reads
    /// <c>scene.RegionInfo.ScopeID</c>, which an uninitialised scene does not have.
    /// </summary>
    static Scene Scene() => (Scene)RuntimeHelpers.GetUninitializedObject(typeof(Scene));

    static string Name(Kind kind) => kind switch
    {
        Kind.NpcRoot => "npc-root",
        Kind.NpcChild => "npc-child",
        Kind.User => "user",
        Kind.Absent => "absent",
        _ => "zero-id",
    };

    static string Lower(UUID value) => value.ToString().ToLowerInvariant();

    static string Hex(byte[] bytes) => Convert.ToHexString(bytes).ToLowerInvariant();

    static string Hex(byte[] bytes, int length) => Convert.ToHexString(bytes, 0, length).ToLowerInvariant();

    static string Repeat(char value, int count) => new(value, count);

    /// <summary>
    /// Set one field of an instance made without its constructor, reading the value
    /// back so a field name that has moved fails here and not later.
    /// </summary>
    static void SetField(object target, string name, object value)
    {
        FieldInfo field = target.GetType().GetField(
            name, BindingFlags.Instance | BindingFlags.NonPublic | BindingFlags.Public);
        if (field is null)
        {
            throw new InvalidOperationException($"{target.GetType().FullName} has no field {name}");
        }

        field.SetValue(target, value);
        // Read back, and compared by value as well as by reference: `m_agentId` is a
        // `UUID`, which is a struct, so boxing each read gives two references that are
        // never the same one. The other four are classes and compare by reference.
        object stored = field.GetValue(target);
        if (!ReferenceEquals(stored, value) && !Equals(stored, value))
        {
            throw new InvalidOperationException(
                $"{target.GetType().FullName}.{name} did not take the value given");
        }
    }

    /// <summary>Set one auto-property through its private setter, as <c>region-write-oracle</c> does.</summary>
    static void SetPrivate(object target, string name, bool value)
    {
        PropertyInfo property = target.GetType().GetProperty(name)
            ?? throw new InvalidOperationException($"{target.GetType().FullName} has no {name}");
        MethodInfo setter = property.GetSetMethod(nonPublic: true)
            ?? throw new InvalidOperationException($"{name} has no private setter");
        setter.Invoke(target, new object[] { value });
    }

    /// <summary>
    /// The capture <c>LLUDPServer.SendPacket</c> (687) is overridden to. <c>virtual</c>
    /// is what makes the seam possible; the override reads nothing of the base and
    /// touches no socket. The list is static because <c>LLUDPServer</c> has no
    /// parameterless constructor (372-374 opens a listener and measures the clock),
    /// so the instance is made without one and the scenarios run one at a time.
    /// </summary>
    sealed class Capture : LLUDPServer
    {
        static readonly List<Packet> Packets = [];

        /// <summary>
        /// Never called. <c>LLUDPServer</c> has no parameterless constructor — 372-374
        /// opens a listener and measures the clock twice — so the implicit one would not
        /// compile, and the instance is made without any constructor at all.
        /// </summary>
        Capture(
            System.Net.IPAddress listenIP,
            uint port,
            int proxyPortOffset,
            Nini.Config.IConfigSource configSource,
            AgentCircuitManager circuitManager)
            : base(listenIP, port, proxyPortOffset, configSource, circuitManager)
        {
        }

        public static List<Packet> Sent => Packets;

        public static void Clear() => Packets.Clear();

        public override void SendPacket(
            LLUDPClient udpClient,
            Packet packet,
            ThrottleOutPacketType category,
            bool allowSplitting,
            UnackedPacketMethod method)
        {
            Packets.Add(packet);
        }
    }
}