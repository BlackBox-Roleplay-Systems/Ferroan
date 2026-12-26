// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// The bytes the dialog family sends, recorded from the assembly that builds
// them. The pin's four sender bodies hand decided fields to OpenMetaverse
// packet classes and string rules, all in the UtopiaSkye.OpenMetaverse 1.2.9
// package (assembly version 1.2.0.0) the pin's Directory.Build.props 30
// references:
//   - LLClientView.SendDialog (3259-3289 at Pin10) builds a ScriptDialogPacket
//     for llDialog: the 255-rule names (the StringToBytes256 wrapper is one
//     line, Utils.StringToBytes(s, 255), Util.cs 2880-2882), the 512-rule
//     message (3269), the texture key and the channel, one ButtonsBlock per
//     label at the 24-rule (3277), and exactly one OwnerDataBlock (3282-3286).
//   - LLClientView.SendTextBoxRequest (13455-13484) builds the same packet
//     class for llTextBox: the zero ImageID (13460), the 512-rule message
//     (13465), the single "!!llTextBox!!" button through the 255-rule (13471)
//     and the one OwnerDataBlock (13475-13481).
//   - LLClientView.SendLoadURL (3246-3257) builds a LoadURLPacket: the
//     255-rule name, message and url over the two keys and the group flag.
//   - LLClientView.SendScriptTeleportRequest (3871-3882) builds a
//     ScriptTeleportRequestPacket: Header.Zerocoded set by hand (3874) over a
//     template that marks the packet Unencoded, the two names through the
//     one-argument Utils.StringToBytes overload (3875-3876) — the overload no
//     Ferroan witness covered before this recording — the position, the zero
//     LookAt and the Options rule (3879: options 3 sends no block, every other
//     value sends one Flags block).
// This oracle runs the package over those assignments and writes every case's
// exact bytes to the fixture the ferroan-scene encoder tests read. It does not
// run Ferroan, builds no Tranquillity source and needs no pin checkout: the
// package version is the whole stack. A packet's ToBytes is the framing
// convention tools/viewer-time-oracle records — a 6-byte transport header, the
// message number and the body; zero-coding happens at send, not in ToBytes.
using System.Text;
using OpenMetaverse;
using OpenMetaverse.Packets;

string version = typeof(Utils).Assembly.GetName().Version?.ToString() ?? "?";
if (version != "1.2.0.0")
{
    Console.Error.WriteLine(
        $"openmetaverse {version}; the recording pins 1.2.0.0 (UtopiaSkye.OpenMetaverse 1.2.9)");
    return 1;
}

if (args.Length < 1)
{
    Console.Error.WriteLine("usage: DialogBytesOracle <output-directory>");
    return 1;
}

Directory.CreateDirectory(args[0]);
string path = Path.Combine(args[0], "dialog-bytes.txt");
using (var writer = new StreamWriter(
           File.Open(path, FileMode.Create, FileAccess.Write, FileShare.Read),
           new UTF8Encoding(encoderShouldEmitUTF8Identifier: false)))
{
    // Explicit LF rather than WriteLine: Environment.NewLine is CRLF on Windows,
    // which a fixture regenerated there would carry into every line the Rust
    // tests compare against. The alert-bytes oracle writes the same way, and the
    // jolt recorders normalize their output the same way.
    writer.Write($"env openmetaverse={version}\n");

    WriteStringRules(writer);
    WritePacketCases(writer);
}

Console.WriteLine($"wrote {path}: the string rules and the packet cases, openmetaverse {version}");

return 0;

// The three string rules the four bodies use, each over its own boundary
// sweep. The 255-rule is already recorded whole in fixtures/alert-bytes/
// str2bytes.txt; these sweeps answer what only the assembly knows about the
// other three: whether the one-argument overload cuts or stops at all, and
// where the 512- and 24-rule bounds land. The names are the ones the fixture
// README and the ferroan-scene tests cite.
void WriteStringRules(StreamWriter writer)
{
    (string Name, string Input)[] oneArg =
    {
        ("empty", ""),
        ("a", "a"),
        ("a300", new string('a', 300)),
        ("a600", new string('a', 600)),
        ("mb-long", new string('é', 300)),
        ("emoji", "tp\U0001F600end"),
        ("embedded-nul-short", "a\0b"),
        ("embedded-nul-long", "a\0b" + new string('x', 300)),
        // The two cases that tell a character-counted array from a
        // UTF-8-byte-counted one: past the NUL stop the array is sized by
        // one or the other, and the recording says which.
        ("nul-only", "\0"),
        ("nul-mb", "a\0" + new string('é', 300)),
    };
    foreach ((string name, string input) in oneArg)
    {
        writer.Write($"str1 {name} in={Hex(input)} out={Out(Utils.StringToBytes(input))}\n");
    }

    (string Name, string Input)[] max512 =
    {
        ("empty", ""),
        ("a510", new string('a', 510)),
        ("a511", new string('a', 511)),
        ("a512", new string('a', 512)),
        ("a600", new string('a', 600)),
        ("mb-straddle", new string('a', 510) + new string('é', 2)),
        ("emoji-straddle", new string('a', 510) + "\U0001F600"),
        ("embedded-nul-short", "a\0b"),
        ("embedded-nul-long", "a\0b" + new string('x', 600)),
    };
    foreach ((string name, string input) in max512)
    {
        writer.Write($"str512 {name} in={Hex(input)} out={Out(Utils.StringToBytes(input, 512))}\n");
    }

    (string Name, string Input)[] max24 =
    {
        ("empty", ""),
        ("a22", new string('a', 22)),
        ("a23", new string('a', 23)),
        ("a24", new string('a', 24)),
        ("a30", new string('a', 30)),
        ("mb-exact-23", new string('a', 21) + "é"),
        ("mb-straddle", new string('a', 22) + "é"),
        ("embedded-nul-short", "a\0b"),
    };
    foreach ((string name, string input) in max24)
    {
        writer.Write($"str24 {name} in={Hex(input)} out={Out(Utils.StringToBytes(input, 24))}\n");
    }
}

// The four bodies' own assemblies, each field assigned exactly as the body
// assigns it and each case's ToBytes recorded whole. The inputs ride on the
// same `in` line the Rust tests read back, so a comparison cannot be matched
// to the wrong case: the strings as their UTF-8 hex, the keys as the dashed
// text handed to UUID.Parse, the numbers in decimal.
void WritePacketCases(StreamWriter writer)
{
    UUID objectId = UUID.Parse("3f7a1c2e-9b4d-4e5f-a6c7-d8e9f0a1b2c3");
    UUID ownerId = UUID.Parse("1a2b3c4d-5e6f-4a7b-8c9d-0e1f2a3b4c5d");
    UUID textureId = UUID.Parse("9e8d7c6b-5a49-4837-2615-04f3e2d1c0b9");

    // SendDialog (3259-3289): llDialog's own shape — three labels, a texture,
    // a channel and both owner names.
    ScriptDialogPacket dialog = new();
    dialog.Data.ObjectID = objectId;
    dialog.Data.ObjectName = Utils.StringToBytes("Dialog Object", 255);
    // this is the username of the *owner*
    dialog.Data.FirstName = Utils.StringToBytes("Test", 255);
    dialog.Data.LastName = Utils.StringToBytes("Avatar", 255);
    dialog.Data.Message = Utils.StringToBytes("Choose a button", 512);
    dialog.Data.ImageID = textureId;
    dialog.Data.ChatChannel = 7;
    dialog.Buttons = new[] { "One", "Two", "Three" }
        .Select(label => new ScriptDialogPacket.ButtonsBlock
        {
            ButtonLabel = Utils.StringToBytes(label, 24),
        })
        .ToArray();
    dialog.OwnerData = new[]
    {
        new ScriptDialogPacket.OwnerDataBlock { OwnerID = ownerId },
    };
    Packet(writer, "ll-dialog-basic", dialog,
        ("objectid", objectId.ToString()),
        ("ownerid", ownerId.ToString()),
        ("objectname", Hex("Dialog Object")),
        ("firstname", Hex("Test")),
        ("lastname", Hex("Avatar")),
        ("msg", Hex("Choose a button")),
        ("texture", textureId.ToString()),
        ("channel", "7"),
        ("labels", string.Join(';', new[] { "One", "Two", "Three" }.Select(Hex))));

    // SendDialog with a 600-character message: the 512-rule cut inside a real
    // packet, the case the string sweep alone would only imply.
    dialog = new();
    dialog.Data.ObjectID = objectId;
    dialog.Data.ObjectName = Utils.StringToBytes("Dialog Object", 255);
    dialog.Data.FirstName = Utils.StringToBytes("Test", 255);
    dialog.Data.LastName = Utils.StringToBytes("Avatar", 255);
    dialog.Data.Message = Utils.StringToBytes(new string('a', 600), 512);
    dialog.Data.ImageID = UUID.Zero;
    dialog.Data.ChatChannel = 0;
    dialog.Buttons = new[]
    {
        new ScriptDialogPacket.ButtonsBlock { ButtonLabel = Utils.StringToBytes("Ok", 24) },
    };
    dialog.OwnerData = new[]
    {
        new ScriptDialogPacket.OwnerDataBlock { OwnerID = ownerId },
    };
    Packet(writer, "ll-dialog-longmsg", dialog,
        ("objectid", objectId.ToString()),
        ("ownerid", ownerId.ToString()),
        ("objectname", Hex("Dialog Object")),
        ("firstname", Hex("Test")),
        ("lastname", Hex("Avatar")),
        ("msg", Hex(new string('a', 600))),
        ("texture", UUID.Zero.ToString()),
        ("channel", "0"),
        ("labels", Hex("Ok")));

    // SendDialog with a 39-character label: the 24-rule cut inside a real
    // packet. Q367's walk refuses longer labels before the door, so this is
    // the encoder's own backstop, the bound the pin's body carries anyway.
    const string longLabel = "A label longer than the twenty-four bound!!";
    dialog = new();
    dialog.Data.ObjectID = objectId;
    dialog.Data.ObjectName = Utils.StringToBytes("Dialog Object", 255);
    dialog.Data.FirstName = Utils.StringToBytes("Test", 255);
    dialog.Data.LastName = Utils.StringToBytes("Avatar", 255);
    dialog.Data.Message = Utils.StringToBytes("Pick one", 512);
    dialog.Data.ImageID = UUID.Zero;
    dialog.Data.ChatChannel = 0;
    dialog.Buttons = new[] { "Ok", longLabel }
        .Select(label => new ScriptDialogPacket.ButtonsBlock
        {
            ButtonLabel = Utils.StringToBytes(label, 24),
        })
        .ToArray();
    dialog.OwnerData = new[]
    {
        new ScriptDialogPacket.OwnerDataBlock { OwnerID = ownerId },
    };
    Packet(writer, "ll-dialog-longlabel", dialog,
        ("objectid", objectId.ToString()),
        ("ownerid", ownerId.ToString()),
        ("objectname", Hex("Dialog Object")),
        ("firstname", Hex("Test")),
        ("lastname", Hex("Avatar")),
        ("msg", Hex("Pick one")),
        ("texture", UUID.Zero.ToString()),
        ("channel", "0"),
        ("labels", string.Join(';', new[] { "Ok", longLabel }.Select(Hex))));

    // SendDialog with every text field empty: the empty var1 arrays inside a
    // real packet, the shape a script's empty strings reach.
    dialog = new();
    dialog.Data.ObjectID = objectId;
    dialog.Data.ObjectName = Utils.StringToBytes("", 255);
    dialog.Data.FirstName = Utils.StringToBytes("", 255);
    dialog.Data.LastName = Utils.StringToBytes("", 255);
    dialog.Data.Message = Utils.StringToBytes("", 512);
    dialog.Data.ImageID = UUID.Zero;
    dialog.Data.ChatChannel = 0;
    dialog.Buttons = new[]
    {
        new ScriptDialogPacket.ButtonsBlock { ButtonLabel = Utils.StringToBytes("", 24) },
    };
    dialog.OwnerData = new[]
    {
        new ScriptDialogPacket.OwnerDataBlock { OwnerID = ownerId },
    };
    Packet(writer, "ll-dialog-empty-names", dialog,
        ("objectid", objectId.ToString()),
        ("ownerid", ownerId.ToString()),
        ("objectname", Hex("")),
        ("firstname", Hex("")),
        ("lastname", Hex("")),
        ("msg", Hex("")),
        ("texture", UUID.Zero.ToString()),
        ("channel", "0"),
        ("labels", Hex("")));

    // SendTextBoxRequest (13455-13484): llTextBox's own shape — the zero
    // ImageID, the single "!!llTextBox!!" button through the 255-rule, and the
    // owner name pair the gated SendTextBoxToUser (DialogModule.cs 166-178)
    // resolved before it reached this body, which is what 13463-13464 write.
    // The pair is the one the llDialog cases carry, so the two senders' name
    // fields are told apart by nothing but the fields only one assigns.
    ScriptDialogPacket textBox = new();
    textBox.Data.ObjectID = objectId;
    textBox.Data.ChatChannel = 3;
    textBox.Data.ImageID = UUID.Zero;
    textBox.Data.ObjectName = Utils.StringToBytes("TextBox Object", 255);
    // this is the username of the *owner*
    textBox.Data.FirstName = Utils.StringToBytes("Test", 255);
    textBox.Data.LastName = Utils.StringToBytes("Avatar", 255);
    textBox.Data.Message = Utils.StringToBytes("Type your reply", 512);
    textBox.Buttons = new[]
    {
        new ScriptDialogPacket.ButtonsBlock { ButtonLabel = Utils.StringToBytes("!!llTextBox!!", 255) },
    };
    textBox.OwnerData = new[]
    {
        new ScriptDialogPacket.OwnerDataBlock { OwnerID = ownerId },
    };
    Packet(writer, "ll-textbox-basic", textBox,
        ("objectid", objectId.ToString()),
        ("ownerid", ownerId.ToString()),
        ("objectname", Hex("TextBox Object")),
        ("firstname", Hex("Test")),
        ("lastname", Hex("Avatar")),
        ("msg", Hex("Type your reply")),
        ("channel", "3"));

    // SendLoadURL (3246-3257): llLoadURL's shape, the group flag false as the
    // Ferroan handler passes it.
    LoadURLPacket loadUrl = new();
    loadUrl.Data.ObjectName = Utils.StringToBytes("LoadURL Object", 255);
    loadUrl.Data.ObjectID = objectId;
    loadUrl.Data.OwnerID = ownerId;
    loadUrl.Data.OwnerIsGroup = false;
    loadUrl.Data.Message = Utils.StringToBytes("Open this page", 255);
    loadUrl.Data.URL = Utils.StringToBytes("https://example.test/page", 255);
    Packet(writer, "loadurl-basic", loadUrl,
        ("objectid", objectId.ToString()),
        ("ownerid", ownerId.ToString()),
        ("objectname", Hex("LoadURL Object")),
        ("group", "0"),
        ("msg", Hex("Open this page")),
        ("url", Hex("https://example.test/page")));

    // SendScriptTeleportRequest (3871-3882): llMapDestination's shape at the
    // options 0 the handler passes — one Flags block carrying zero — with the
    // hand-set Zerocoded the sender puts on, the two names through the
    // one-argument overload and the zero LookAt.
    ScriptTeleportRequestPacket teleport = new();
    teleport.Header.Zerocoded = true;
    teleport.Data.ObjectName = Utils.StringToBytes("Teleport Object");
    teleport.Data.SimName = Utils.StringToBytes("Test Sim");
    teleport.Data.SimPosition = new Vector3(128.5f, 64.25f, 30.0f);
    teleport.Data.LookAt = Vector3.Zero;
    teleport.Options = new[]
    {
        new ScriptTeleportRequestPacket.OptionsBlock { Flags = (uint)0 },
    };
    Packet(writer, "teleport-options-0", teleport,
        ("objname", Hex("Teleport Object")),
        ("simname", Hex("Test Sim")),
        ("pos", "128.5;64.25;30"),
        ("options", "0"));

    // The same body at options 3: the pin's rule sends no Options block, and
    // what an empty variable block list writes is only known from the class.
    teleport = new();
    teleport.Header.Zerocoded = true;
    teleport.Data.ObjectName = Utils.StringToBytes("Teleport Object");
    teleport.Data.SimName = Utils.StringToBytes("Test Sim");
    teleport.Data.SimPosition = new Vector3(128.5f, 64.25f, 30.0f);
    teleport.Data.LookAt = Vector3.Zero;
    teleport.Options = Array.Empty<ScriptTeleportRequestPacket.OptionsBlock>();
    Packet(writer, "teleport-options-3", teleport,
        ("objname", Hex("Teleport Object")),
        ("simname", Hex("Test Sim")),
        ("pos", "128.5;64.25;30"),
        ("options", "3"));

    // And at options 1: the one-Flags-block form with a nonzero value.
    teleport = new();
    teleport.Header.Zerocoded = true;
    teleport.Data.ObjectName = Utils.StringToBytes("Teleport Object");
    teleport.Data.SimName = Utils.StringToBytes("Test Sim");
    teleport.Data.SimPosition = new Vector3(128.5f, 64.25f, 30.0f);
    teleport.Data.LookAt = Vector3.Zero;
    teleport.Options = new[]
    {
        new ScriptTeleportRequestPacket.OptionsBlock { Flags = (uint)1 },
    };
    Packet(writer, "teleport-options-1", teleport,
        ("objname", Hex("Teleport Object")),
        ("simname", Hex("Test Sim")),
        ("pos", "128.5;64.25;30"),
        ("options", "1"));

    // The same body at options 0 with a 300-character object name, the one
    // input the cases above cannot carry: the template declares both teleport
    // names `Variable 1` (message_template.msg 4371), a one-byte count in front
    // of the array, while the one-argument overload returns the whole input's
    // UTF-8 length plus one and caps nothing. The array is then 301 bytes under
    // a count byte of 45, the length taken as a `byte`, and the packet
    // desynchronizes past 255. This is recorded, not ported: the Rust witness
    // reads the case back and holds both answers side by side, the assembly's
    // and `Writer::var1`'s, which cuts the array at the count's own width.
    string longName = new string('t', 300);
    teleport = new();
    teleport.Header.Zerocoded = true;
    teleport.Data.ObjectName = Utils.StringToBytes(longName);
    teleport.Data.SimName = Utils.StringToBytes("Test Sim");
    teleport.Data.SimPosition = new Vector3(128.5f, 64.25f, 30.0f);
    teleport.Data.LookAt = Vector3.Zero;
    teleport.Options = new[]
    {
        new ScriptTeleportRequestPacket.OptionsBlock { Flags = (uint)0 },
    };
    Packet(writer, "teleport-longname", teleport,
        ("objname", Hex(longName)),
        ("simname", Hex("Test Sim")),
        ("pos", "128.5;64.25;30"),
        ("options", "0"));
}

void Packet(StreamWriter writer, string name, Packet packet, params (string Key, string Value)[] inputs)
{
    writer.Write($"pkt {name}\n");
    writer.Write($"in {string.Join(' ', inputs.Select(input => $"{input.Key}={input.Value}"))}\n");
    writer.Write($"out {Convert.ToHexString(packet.ToBytes())}\n");
}

static string Hex(string text) => Convert.ToHexString(Encoding.UTF8.GetBytes(text));

static string Out(byte[] bytes) => bytes.Length == 0 ? "-" : Convert.ToHexString(bytes);