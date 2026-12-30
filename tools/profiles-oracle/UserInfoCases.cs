// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// Q921 (row P5.119): the one packet `LLClientView.SendUserInfoReply` writes for a
// viewer's (399) `UserInfoRequest`, measured at the pin.
//
// The sender under test is the pinned one. `SendUserInfoReply`
// (LLClientView.cs 4453-4468) is a public instance method that reads two things off
// the client and nothing else — `m_agentId` at 4457 and `m_udpServer`, which
// `OutPacket` (12895) reaches — so unlike `botprofile` this probe needs no scene, no
// presence graph and no `UserProfileModule`: an `LLClientView` made without its
// constructor, with those two fields set, is the whole harness. The three arguments
// are the ones `HandleUserInfoRequest`'s `else` (9552) passes and the ones
// `UserProfileModule.UserPreferencesRequest` (1532) passes after a service answered,
// and both go in unmodified, so the recorded (400) is what the pin builds and not a
// reading of it.
//
// What the rows are for. `DirectoryVisibility` is one of two six- or seven-byte
// literals 4461 derives from `visible`, `IMViaEMail` is a `BOOL` at 4460, and `EMail`
// is the one-argument `Utils.StringToBytes(email)` at 4463, which caps nothing and
// whose rule for a NUL inside the text is the one thing a reader cannot settle by
// reading `OpenMetaverse.Types`' source at this pin. So the email rows carry the
// bytes: an empty text, an ASCII one, one wider than one byte a code unit, one with a
// NUL in the middle, one that starts with a NUL, one that already carries the
// terminator a viewer-typed field has, and one past the width the field's `Variable 2`
// declaration gives it. The last of those is the row that names the divergence: the
// pin sizes the array from the whole text and then writes the count into a u16, so
// `plain_len` and the array length it records disagree above 65535, and Ferroan cuts
// and reports instead (`docs/found/Q921.md`, `docs/limits/`). Recording it here is
// what makes that a recorded decision and not a guess.
//
// `strings` measures `Utils.StringToBytes` on its own, apart from any packet, so the
// rule the seven email rows show is the rule and not an artefact of the encoder.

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

/// <summary>
/// The pinned answer to a viewer's <c>UserInfoRequest</c> (399), measured at Pin10
/// <c>7dbaf74dd6</c>.
/// </summary>
public static class UserInfoCases
{
    /// <summary>The pin this file measures, recorded in the fixture's header.</summary>
    const string Pin = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

    /// <summary>The asker, whose id is the (400)'s only id. `SendUserInfoReply` takes none.</summary>
    static readonly UUID Viewer = UUID.Parse("00000000-0000-0000-0000-0000000000aa");

    /// <summary>
    /// A text past the width <c>UserInfoReply</c>'s <c>UserData.EMail</c> declaration
    /// gives it (<c>Variable 2</c>, message_template.msg 8641): the one input on which
    /// the pin's uncapped array and the packet's u16 count disagree.
    /// </summary>
    const int PastWidth = 70_000;

    /// <summary>
    /// Every case the row names, run through the pinned sender one at a time. The
    /// first is the whole of `HandleUserInfoRequest`'s `else`: a region with no
    /// subscriber still answers, and answers these three.
    /// </summary>
    public static int Run()
    {
        var cases = new JsonArray
        {
            Observe("no-subscriber", false, true, ""),
            Observe("im-via-email", true, true, ""),
            Observe("hidden", false, false, ""),
            Observe("hidden-and-im-via-email", true, false, ""),
            Observe("email-ascii", true, true, "viewer@example.test"),
            Observe("email-wide", true, true, "vérité@example.test"),
            Observe("email-nul-inside", true, true, "before\0after"),
            Observe("email-nul-leading", true, true, "\0after"),
            Observe("email-nul-trailing", true, true, "trailing\0"),
            Observe("email-300", true, true, Repeat('n', 300)),
            Observe("email-past-the-width", true, true, Repeat('n', PastWidth)),
        };

        var strings = new JsonArray
        {
            Measure("empty", ""),
            Measure("the-two-literals", "default"),
            Measure("hidden-literal", "hidden"),
            Measure("ascii", "viewer@example.test"),
            Measure("wide", "vérité@example.test"),
            Measure("nul-inside", "before\0after"),
            Measure("nul-leading", "\0after"),
            Measure("nul-trailing", "trailing\0"),
            // The four rows below settle the rule the three above leave open. The
            // first run recorded `trailing\0` at nine bytes and `before\0after` at
            // thirteen, and no formula reading either alone says which of the two
            // the next case follows: one ends its text with the NUL and the other
            // does not, and both stop their content at it. So the ending is measured
            // on its own — a lone NUL, a two-byte text ending in one, a text with two
            // NULs ending in one, and a NUL pair in the middle of an ASCII run.
            Measure("nul-only", "\0"),
            Measure("nul-only-twice", "\0\0"),
            Measure("wide-then-nul", "vé\0"),
            Measure("nul-pair-inside", "ab\0\0cd"),
            Measure("two-nuls-ending", "abc\0def\0"),
            Measure("at-the-width", Repeat('n', 65_534)),
            Measure("past-the-width", Repeat('n', PastWidth)),
        };

        Console.WriteLine(new JsonObject
        {
            ["pin"] = Pin,
            ["runtime"] = RuntimeInformation.FrameworkDescription,
            ["openmetaverse"] = "1.2.9",
            ["sender"] = "LLClientView.SendUserInfoReply (LLClientView.cs 4453-4468)",
            ["no_subscriber_answer"] = "LLClientView.cs 9552: SendUserInfoReply(false, true, \"\")",
            ["caller"] = "UserProfileModule.UserPreferencesRequest (UserProfileModule.cs 1532)",
            ["agent_id_is"] = "m_agentId (4457), the circuit's own; the packet carries no other id",
            ["visibility_literals"] = new JsonObject
            {
                ["visible"] = "default",
                ["hidden"] = "hidden",
                ["widths_units"] = 7,
                ["widths_bytes"] = 7,
            },
            ["email_rule"] = "Utils.StringToBytes(email), one argument, 4463; caps nothing",
            ["template"] = "message_template.msg 8632-8643: UserInfoReply Low 400 NotTrusted "
                + "Unencoded; IMViaEMail BOOL, DirectoryVisibility Variable 1, EMail Variable 2",
            ["agent_id"] = Lower(Viewer),
            ["past_width"] = PastWidth,
            ["cases"] = cases,
            ["strings"] = strings,
        }.ToJsonString(new JsonSerializerOptions { WriteIndented = true }));

        return 0;
    }

    /// <summary>
    /// One call to the pinned sender, with the packet it put on the wire read back out
    /// of the capture field by field.
    /// </summary>
    static JsonObject Observe(string name, bool imViaEmail, bool visible, string email)
    {
        // No constructor: the real one needs a socket, a circuit code and a scene, and
        // the sender reads `m_agentId` and `m_udpServer` and nothing else.
        var view = (LLClientView)RuntimeHelpers.GetUninitializedObject(typeof(LLClientView));
        SetField(view, "m_agentId", Viewer);
        Capture.Clear();
        SetField(view, "m_udpServer", RuntimeHelpers.GetUninitializedObject(typeof(Capture)));

        var row = new JsonObject
        {
            ["name"] = name,
            ["im_via_email"] = imViaEmail,
            ["visible"] = visible,
            ["email_units"] = email.Length,
            ["email_bytes"] = Encoding.UTF8.GetByteCount(email),
        };
        TextField(row, "email", email);

        string threw = null;
        try
        {
            view.SendUserInfoReply(imViaEmail, visible, email);
        }
        catch (Exception error)
        {
            threw = error.GetType().Name;
        }

        row["sent"] = Capture.Sent.Count;
        row["threw"] = threw;
        foreach (Packet packet in Capture.Sent)
        {
            if (packet is UserInfoReplyPacket reply)
            {
                row["reply"] = Reply(reply, email);
            }
            else
            {
                row["unexpected"] = packet.Type.ToString();
            }
        }

        return row;
    }

    /// <summary>
    /// The (400) exactly as `SendUserInfoReply` (4453-4468) filled it. The fields are
    /// read first and the packet's bytes after, under a second guard: the one row past
    /// the width is the row where the two can part company, and an encoder that
    /// refuses a 70001-byte array under a <c>Variable 2</c> count is a finding about
    /// the encoder that must not cost the row its field values.
    /// </summary>
    static JsonObject Reply(UserInfoReplyPacket packet, string email)
    {
        var row = new JsonObject
        {
            ["type"] = packet.Type.ToString(),
            ["agent_id"] = Lower(packet.AgentData.AgentID),
            ["im_via_email"] = packet.UserData.IMViaEMail,
            ["directory_visibility_hex"] = Hex(packet.UserData.DirectoryVisibility),
            ["directory_visibility_len"] = packet.UserData.DirectoryVisibility.Length,
            ["email_units_of_input"] = email.Length,
        };
        HexField(row, "email_hex", packet.UserData.EMail);
        // The array the sender built and the bytes the packet wrote: the pair agrees
        // below the width and is what shows the u16 count truncating above it.
        row["email_len"] = packet.UserData.EMail.Length;
        try
        {
            Wire(packet, row);
        }
        catch (Exception error)
        {
            row["wire_threw"] = error.GetType().Name;
        }

        return row;
    }

    /// <summary>
    /// One text through the one-argument overload on its own, so the rule the email
    /// rows show is measured apart from the packet that carries it.
    /// </summary>
    static JsonObject Measure(string name, string text)
    {
        byte[] bytes = Utils.StringToBytes(text);
        // Where the text stops under the rule: the first NUL's code unit, or the whole
        // text. Recorded rather than left to the reader, because a row whose `out_len`
        // is short is only explicable once this is known.
        int nul = text.IndexOf('\0');
        var row = new JsonObject
        {
            ["name"] = name,
            ["text_units"] = text.Length,
            ["text_bytes"] = Encoding.UTF8.GetByteCount(text),
            ["nul_at_units"] = nul,
            ["out_len"] = bytes.Length,
        };
        TextField(row, "text", text);
        HexField(row, "out_hex", bytes);
        return row;
    }

    /// <summary>
    /// The text a row measured, so a test can replay it. Verbatim up to 256 code
    /// units; above that, the one character every unit repeats and the count of them,
    /// which is all the two long rows are and keeps a 70000-unit string out of a
    /// fixture whose other rows are twenty-four bytes. System.Text.Json escapes the
    /// U+0000 the NUL rows carry as <c>\u0000</c>, so a verbatim text round-trips
    /// through JSON with its NULs and a test reads the same string back.
    /// </summary>
    const int TextVerbatimUpTo = 256;

    static void TextField(JsonObject row, string key, string text)
    {
        if (text.Length <= TextVerbatimUpTo)
        {
            row[key] = text;
            return;
        }

        if (text.Any(character => character != text[0]))
        {
            throw new InvalidOperationException($"{key} is not one character repeated");
        }

        row[key + "_repeat_hex"] = Hex(Encoding.UTF8.GetBytes(text[..1]));
        row[key + "_repeat_units"] = text.Length;
    }

    /// <summary>
    /// The bytes one packet is worth on the wire: the pinned OpenMetaverse's own
    /// <c>ToBytes</c>, then <c>Helpers.ZeroEncode</c> over it, the two calls the send
    /// path makes (<c>LLUDPServer.cs</c> 705 and 763-794). As in `BotProfileCases.cs`:
    /// the capture overrides <c>SendPacket</c> (687-709) and so collects the packet
    /// before either call, so these are the probe's own serialisation and not one the
    /// final send reported — <c>SendPacketFinal</c> (1077), which 828 inside
    /// <c>SendPacketData</c> reaches, never runs here. The datagram's sequence is not
    /// written here, so this is the body and not the whole datagram.
    /// </summary>
    static void Wire(Packet packet, JsonObject row)
    {
        byte[] plain = packet.ToBytes();
        // Sized from the plain length and not fixed at the 1400 `BotProfileCases.cs`
        // uses: the zero coder's output is not bounded by the input's, and the one row
        // past the width would otherwise run the encode off the end of the buffer and
        // record a throw that belongs to this probe and not to the pin.
        byte[] buffer = new byte[plain.Length * 2 + 1400];
        int zero = Helpers.ZeroEncode(plain, plain.Length, buffer);
        row["type"] = packet.Type.ToString();
        row["zerocoded"] = packet.Header.Zerocoded;
        row["plain_len"] = plain.Length;
        row["zero_len"] = zero;
        HexField(row, "plain_hex", plain);
        HexField(row, "zero_hex", buffer, zero);
    }

    /// <summary>
    /// A byte array as hex under <paramref name="key"/>. Below
    /// <see cref="HexCutAbove"/> the whole array goes and the key is the plain one;
    /// above it only the first and last thirty-two bytes do, under
    /// <c>*_head</c> and <c>*_tail</c>, with the length and the count of bytes the hex
    /// stands for beside them.
    ///
    /// The cut exists for one row. `email-past-the-width` carries a 70001-byte array,
    /// whose full hex would be a quarter of a megabyte in a fixture whose other ten
    /// rows are twenty-four bytes each, and the two ends plus the length are all a
    /// reader can ask of it: what the row witnesses is that the array is the whole
    /// text and the packet's count is not. Every other row is recorded whole, so a
    /// test comparing bytes compares bytes and not a digest.
    /// </summary>
    const int HexCutAbove = 4096;

    /// <summary>The bytes a cut hex shows at each end.</summary>
    const int HexCutEnds = 32;

    static void HexField(JsonObject row, string key, byte[] bytes) => HexField(row, key, bytes, bytes.Length);

    static void HexField(JsonObject row, string key, byte[] bytes, int length)
    {
        if (length <= HexCutAbove)
        {
            row[key] = Hex(bytes, length);
            return;
        }

        int head = Math.Min(HexCutEnds, length);
        int tail = Math.Min(HexCutEnds, length - head);
        row[key + "_head"] = Hex(bytes, head);
        row[key + "_tail"] = Hex(bytes, length - tail, tail);
        row[key + "_units"] = length;
    }

    static string Lower(UUID value) => value.ToString().ToLowerInvariant();

    static string Hex(byte[] bytes) => Convert.ToHexString(bytes).ToLowerInvariant();

    static string Hex(byte[] bytes, int length) =>
        Convert.ToHexString(bytes, 0, length).ToLowerInvariant();

    static string Hex(byte[] bytes, int start, int length) =>
        Convert.ToHexString(bytes, start, length).ToLowerInvariant();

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
        // never the same one.
        object stored = field.GetValue(target);
        if (!ReferenceEquals(stored, value) && !Equals(stored, value))
        {
            throw new InvalidOperationException(
                $"{target.GetType().FullName}.{name} did not take the value given");
        }
    }

    /// <summary>
    /// The capture `LLUDPServer.SendPacket` (687) is overridden to, as in
    /// `BotProfileCases.cs`: <c>virtual</c> is what makes the seam possible, the
    /// override reads nothing of the base and touches no socket, and the list is
    /// static because <c>LLUDPServer</c> has no parameterless constructor
    /// (372-374 opens a listener and measures the clock).
    /// </summary>
    sealed class Capture : LLUDPServer
    {
        static readonly List<Packet> Packets = [];

        /// <summary>
        /// Never called. `LLUDPServer` has no parameterless constructor, so the
        /// implicit one would not compile and the instance is made without any
        /// constructor at all.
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