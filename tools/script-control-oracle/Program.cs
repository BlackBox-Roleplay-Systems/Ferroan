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
// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// Ground truth for Q846 (P4.11a), the viewer's script control: the
// IEventQueue.ScriptRunningReply element a region answers on its event queue,
// and the three inbound datagrams a viewer sends to read, start, stop and reset
// a prim's script.
//
//   Source/OpenSim.Region.ClientStack.LindenCaps/EventQueue/
//       EventQueueGetHandlers.cs    StartEvent           48-56
//                                   EndEventToBytes      68-73
//                                   ScriptRunningEvent   409-435, the
//                                     compile-target arm 417-426, the engine
//                                     arm 427-430 and the Enqueue 434; the
//                                     five-argument form forwards null, null
//                                     at 400-401
//       Source/OpenSim.Framework/ScriptCompileTarget.cs  Unspecified 21,
//                                     Luau 24, LslOnLuau 27
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
//
// The three method bodies below are those methods, copied. The encoder is
// libopenmetaverse's LLSDxmlEncode2 (OpenMetaverse.StructuredData/LLSD/
// LLSDxmlEncode.cs 40) and not this repository's Source/OpenSim.Framework/
// LLSDxmlEncode.cs 38, a class of the same shape named LLSDxmlEncode that takes
// a StringBuilder; the uuid text comes from the same package's
// OpenMetaverse.Types/OSUTF8.cs 632-638 into UtilsConversions.cs 3549. The three
// datagrams are filled and encoded by the generated packet classes those
// packages carry, the classes tools/reference-oracle/Packets.cs 461 fills, over
// the layout libopenmetaverse's data/message_template.msg gives them
// (copied here as crates/ferroan-protocol/message_template.msg:
// GetScriptRunning 5451-5460, ScriptRunningReply 5462-5472, SetScriptRunning
// 5475-5490, ScriptReset 5492-5505).
//   OpenSim-NGC/libopenmetaverse @ a3596616c1c8cf23d2cfb9c71e0b0b4dd36d7d6b
//
// Three arguments are parameterised rather than copied, and none reaches a
// byte the encoder did not write itself. ScriptCompileTarget is
// OpenSim.Framework.ScriptCompileTarget (ScriptCompileTarget.cs 18-28), a
// server-side enum the packages do not carry, so the target arrives as a byte
// holding the pin's own values and the two comparisons at 417 and 425 are
// written against those numbers. The two engine arguments are the strings
// LLClientView.cs 3711-3712 passes, which neither this tool nor the packages
// can produce: the first is `Scene.GetScriptEngineRunning` (Scene.Inventory.cs
// 321-331), the ScriptEngineName of the first loaded IScriptModule whose
// HasScript answers, and the second is `Scene.GetScriptEngineChoice` (334-338),
// ScriptEngineChoices.NameFor over FromFlags of the item's flags
// (ScriptCompileTarget.cs 190, 193, 215-223, 245-249). Both are a name from the
// two-row table at 209-213 or `string.Empty`, and a Ferroan region holds every
// script on one engine, so the cases below carry those names and the empty
// string; the encoder's two arms at 427-430 are what is recorded, and which
// name a given region answers is the scene's own question.
//
// The `*-fill` datagram lines carry the same ids every fixtures/oracle/packet
// datagram carries, so a Rust test can require each one to equal the committed
// capture; the `*-distinct` lines carry two ids that differ from each other, so
// a reader that swaps ObjectID and ItemID differs on those four and on the
// element too, where the shared capture's single fill value cannot tell the two
// fields apart.
//
// usage: ScriptControlOracle generate|verify <directory>

using System;
using System.IO;
using System.Reflection;
using System.Security.Cryptography;
using System.Text;
using OpenMetaverse;
using OpenMetaverse.Packets;
using OpenMetaverse.StructuredData;

const string Pin = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";
const string Libomv = "a3596616c1c8cf23d2cfb9c71e0b0b4dd36d7d6b";

// The pin's own values (ScriptCompileTarget.cs 21, 24, 27).
const byte Unspecified = 0;
const byte Luau = 1;
const byte LslOnLuau = 2;

if (args.Length != 2 || (args[0] != "generate" && args[0] != "verify"))
{
    Console.Error.WriteLine("usage: ScriptControlOracle generate|verify <directory>");
    return 2;
}

string action = args[0];
string directory = Path.GetFullPath(args[1]);

// The assemblies that produce the bytes below, checked before anything is
// written. The informational version carries the NuGet version and the
// libopenmetaverse commit the package was built from, so a package move or a
// different build fails the run instead of quietly recording other bytes.
const string Package = "1.2.9+a3596616c1";
foreach (Assembly assembly in new[] { typeof(LLSDxmlEncode2).Assembly, typeof(GetScriptRunningPacket).Assembly })
{
    string version = assembly.GetCustomAttribute<AssemblyInformationalVersionAttribute>()?.InformationalVersion;
    if (version != Package)
    {
        Console.Error.WriteLine($"unexpected {assembly.GetName().Name}: {version ?? "none"}, expected {Package}");
        return 1;
    }
}

// EventQueueGetHandlers.cs 48-56, verbatim.
static osUTF8 StartEvent(string eventName)
{
    osUTF8 sb = OSUTF8Cached.Acquire();
    LLSDxmlEncode2.AddMap(sb);
    LLSDxmlEncode2.AddElem("message", eventName, sb);
    LLSDxmlEncode2.AddMap("body", sb);

    return sb;
}

// EventQueueGetHandlers.cs 68-73, verbatim.
static byte[] EndEventToBytes(osUTF8 sb)
{
    LLSDxmlEncode2.AddEndMap(sb); // close body
    LLSDxmlEncode2.AddEndMap(sb); // close event
    return OSUTF8Cached.GetArrayAndRelease(sb);
}

// EventQueueGetHandlers.cs 409-435, the seven-argument form LLClientView.cs
// 3710-3712 takes where WantsScriptEngines (3719-3724) sees
// Caps.CapsFlags.ScriptEngineChoice. A null `engine` is the five-argument form
// 400-401 forwards, so 427's `engine is not null` is false and neither engine
// field is written; `engineChoice ?? string.Empty` is 429's own coalescing.
static byte[] ScriptRunningEvent(UUID objectID, UUID itemID, bool running, byte target,
    string engine, string engineChoice)
{
    osUTF8 sb = StartEvent("ScriptRunningReply");
    LLSDxmlEncode2.AddArrayAndMap("Script", sb);
    LLSDxmlEncode2.AddElem("ObjectID", objectID, sb);
    LLSDxmlEncode2.AddElem("ItemID", itemID, sb);
    LLSDxmlEncode2.AddElem("Running", running, sb);
    if (target == Unspecified) // ScriptCompileTarget.Unspecified, ScriptCompileTarget.cs 21
    {
        LLSDxmlEncode2.AddElem("Mono", true, sb);
    }
    else
    {
        LLSDxmlEncode2.AddElem("Mono", false, sb);
        LLSDxmlEncode2.AddElem("Luau", true, sb);
        LLSDxmlEncode2.AddElem("LuauLanguage", target == Luau, sb); // .Luau, 24
    }
    if (engine is not null)
    {
        LLSDxmlEncode2.AddElem("Engine", engine, sb);
        LLSDxmlEncode2.AddElem("EngineChoice", engineChoice ?? string.Empty, sb);
    }
    LLSDxmlEncode2.AddEndMapAndArray(sb);
    return EndEventToBytes(sb);
}

static string Hex(byte[] bytes)
{
    return Convert.ToHexString(bytes).ToLowerInvariant();
}

static string Target(byte value)
{
    return value switch
    {
        Unspecified => "unspecified",
        Luau => "luau",
        LslOnLuau => "lsluau",
        _ => throw new InvalidOperationException("unknown compile target " + value),
    };
}

static string Lower(bool value)
{
    return value ? "true" : "false";
}

// The two ids the Rust tests use for a prim's own object and its script item,
// distinct from each other, and the zero id a viewer's "no object" asks about.
UUID part = UUID.Parse("00000000-0000-0000-0000-000084600001");
UUID item = UUID.Parse("00000000-0000-0000-0000-000084600011");
UUID zero = UUID.Parse("00000000-0000-0000-0000-000000000000");

// The id every fixtures/oracle/packet datagram carries
// (tools/reference-oracle/Packets.cs 80, docs/PROTOCOL.md 159), and the agent
// and session those captures post under.
UUID fill = UUID.Parse("00112233-4455-6677-8899-aabbccddeeff");

var sb = new StringBuilder();
sb.Append("# Q846 script-control oracle: the ScriptRunningReply element a region\n");
sb.Append("# answers on its event queue, and the three message types a viewer sends to\n");
sb.Append("# read, start, stop and reset a prim's script.\n");
sb.Append($"# pin {Pin} (EventQueueGetHandlers.cs, ScriptCompileTarget.cs)\n");
sb.Append($"# libopenmetaverse {Libomv} (LLSDxmlEncode2, the generated packet classes)\n");
sb.Append("# UtopiaSkye.OpenMetaverse 1.2.9, the version the pin's Directory.Build.props 30-34 injects\n");
sb.Append($"# part {part} item {item} zero {zero} fill {fill}\n");
sb.Append("# element lines: case, target (the pin's ScriptCompileTarget byte), the two\n");
sb.Append("#   ids, running, engines (on where the case passes an engine and so 427\n");
sb.Append("#   writes the two fields), the engine and engine-choice text that case\n");
sb.Append("#   passes -- empty where the pin's scene reads answer string.Empty --\n");
sb.Append("#   then the element's bytes as xml=\n");
sb.Append("# datagram lines: case, message, type, agent and session where the message\n");
sb.Append("#   has an AgentData block, the two ids, running where the message carries\n");
sb.Append("#   one, equals= where a fill case is a committed capture, then hex=\n");
sb.Append("# The four *-distinct datagrams differ from their fill case in the two ids\n");
sb.Append("# alone, and the three *-fill cases differ from the distinct ones in the two\n");
sb.Append("# ids and in nothing else. A fill case carries one uuid in both fields, so a\n");
sb.Append("# reader that swaps ObjectID and ItemID is invisible on those three lines and\n");
sb.Append("# differs on the four distinct ones, which is the whole reason the distinct\n");
sb.Append("# lines are recorded beside the committed captures. A reader that drops the\n");
sb.Append("# Running byte differs on the three SetScriptRunning lines and on no datagram\n");
sb.Append("# else, because GetScriptRunning and ScriptReset carry no such byte: both\n");
sb.Append("# distinct ones carry it, true and false, and set-running-fill carries it\n");
sb.Append("# too. The element's unspecified-stopped line carries Running false, so it\n");
sb.Append("# witnesses the byte's value and not only its presence.\n");
sb.Append("# The element's four target cases are the pin's three ScriptCompileTarget\n");
sb.Append("# values and the stopped state; message_template.msg 5470 comments the\n");
sb.Append("# template's own Mono field out with \"Added to LLSD message\", which is\n");
sb.Append("# where the element's Mono, Luau and LuauLanguage fields come from.\n");
sb.Append("# The four engines=on cases carry the names the pin's two-row table holds\n");
sb.Append("# (ScriptCompileTarget.cs 209-213) and the empty string Scene.GetScriptEngineRunning\n");
sb.Append("# (Scene.Inventory.cs 321-331) and GetScriptEngineChoice (334-338) answer when no\n");
sb.Append("# engine holds the script and no choice is saved with it. LLClientView.cs\n");
sb.Append("# 3711-3712 passes neither as null, so 429's `?? string.Empty` is not\n");
sb.Append("# reached by a real caller and no case records it.\n");

var element_cases = new (string name, byte target, UUID objectID, UUID itemID, bool running,
    string engine, string choice)[]
{
    ("unspecified-running", Unspecified, part, item, true, null, null),
    ("unspecified-stopped", Unspecified, part, item, false, null, null),
    ("luau-running", Luau, part, item, true, null, null),
    ("lsluau-running", LslOnLuau, part, item, true, null, null),
    ("object-nil", Unspecified, zero, item, true, null, null),
    ("both-nil", Unspecified, zero, zero, true, null, null),
    // The four a viewer that listed SetScriptEngine is answered with. The first
    // is what a Ferroan region answers for a script its thread holds: the one
    // engine it links, and no engine saved with the script.
    ("engines-held", Unspecified, part, item, true, "InWorldz.Phlox", ""),
    ("engines-yengine-choice", Unspecified, part, item, true, "InWorldz.Phlox", "YEngine"),
    ("engines-no-engine", Unspecified, part, item, true, "", ""),
    ("engines-luau-held", Luau, part, item, true, "InWorldz.Phlox", ""),
};

foreach (var c in element_cases)
{
    byte[] bytes = ScriptRunningEvent(c.objectID, c.itemID, c.running, c.target, c.engine,
        c.choice);
    sb.Append(
        $"element case={c.name} target={Target(c.target)} object={c.objectID} item={c.itemID} " +
        $"running={Lower(c.running)} engines={(c.engine is null ? "off" : "on")}" +
        (c.engine is null ? "" : $" engine={c.engine} choice={c.choice}") +
        $" xml={Encoding.UTF8.GetString(bytes)}\n");
}

var get_distinct = new GetScriptRunningPacket();
get_distinct.Script.ObjectID = part;
get_distinct.Script.ItemID = item;

var set_running_distinct = new SetScriptRunningPacket();
set_running_distinct.AgentData.AgentID = fill;
set_running_distinct.AgentData.SessionID = fill;
set_running_distinct.Script.ObjectID = part;
set_running_distinct.Script.ItemID = item;
set_running_distinct.Script.Running = true;

var set_stopped_distinct = new SetScriptRunningPacket();
set_stopped_distinct.AgentData.AgentID = fill;
set_stopped_distinct.AgentData.SessionID = fill;
set_stopped_distinct.Script.ObjectID = part;
set_stopped_distinct.Script.ItemID = item;
set_stopped_distinct.Script.Running = false;

var reset_distinct = new ScriptResetPacket();
reset_distinct.AgentData.AgentID = fill;
reset_distinct.AgentData.SessionID = fill;
reset_distinct.Script.ObjectID = part;
reset_distinct.Script.ItemID = item;

var get_fill = new GetScriptRunningPacket();
get_fill.Script.ObjectID = fill;
get_fill.Script.ItemID = fill;

var set_fill = new SetScriptRunningPacket();
set_fill.AgentData.AgentID = fill;
set_fill.AgentData.SessionID = fill;
set_fill.Script.ObjectID = fill;
set_fill.Script.ItemID = fill;
set_fill.Script.Running = true;

var reset_fill = new ScriptResetPacket();
reset_fill.AgentData.AgentID = fill;
reset_fill.AgentData.SessionID = fill;
reset_fill.Script.ObjectID = fill;
reset_fill.Script.ItemID = fill;

sb.Append(
    $"datagram case=get-distinct message=GetScriptRunning type=243 " +
    $"object={part} item={item} hex={Hex(get_distinct.ToBytes())}\n");
sb.Append(
    $"datagram case=set-running-distinct message=SetScriptRunning type=245 " +
    $"agent={fill} session={fill} object={part} item={item} running=true hex={Hex(set_running_distinct.ToBytes())}\n");
sb.Append(
    $"datagram case=set-stopped-distinct message=SetScriptRunning type=245 " +
    $"agent={fill} session={fill} object={part} item={item} running=false hex={Hex(set_stopped_distinct.ToBytes())}\n");
sb.Append(
    $"datagram case=reset-distinct message=ScriptReset type=246 " +
    $"agent={fill} session={fill} object={part} item={item} hex={Hex(reset_distinct.ToBytes())}\n");
sb.Append(
    $"datagram case=get-fill message=GetScriptRunning type=243 " +
    $"object={fill} item={fill} equals=packet/GetScriptRunning.bin hex={Hex(get_fill.ToBytes())}\n");
sb.Append(
    $"datagram case=set-running-fill message=SetScriptRunning type=245 " +
    $"agent={fill} session={fill} object={fill} item={fill} running=true " +
    $"equals=packet/SetScriptRunning.bin hex={Hex(set_fill.ToBytes())}\n");
sb.Append(
    $"datagram case=reset-fill message=ScriptReset type=246 " +
    $"agent={fill} session={fill} object={fill} item={fill} " +
    $"equals=packet/ScriptReset.bin hex={Hex(reset_fill.ToBytes())}\n");

byte[] encoded = new UTF8Encoding(encoderShouldEmitUTF8Identifier: false).GetBytes(sb.ToString());
string digest = Convert.ToHexString(SHA256.HashData(encoded)).ToLowerInvariant();
Directory.CreateDirectory(directory);
string casesPath = Path.Combine(directory, "cases.txt");
string digestPath = Path.Combine(directory, "digest.txt");

if (action == "verify")
{
    if (!File.Exists(casesPath) || !File.Exists(digestPath))
    {
        Console.Error.WriteLine("script-control fixture is missing");
        return 1;
    }
    byte[] stored = File.ReadAllBytes(casesPath);
    string storedDigest = File.ReadAllText(digestPath).Trim();
    if (!stored.AsSpan().SequenceEqual(encoded) || storedDigest != digest)
    {
        Console.Error.WriteLine($"script-control fixture differs: {digest}");
        return 1;
    }
}
else
{
    File.WriteAllBytes(casesPath, encoded);
    File.WriteAllText(digestPath, digest + "\n", new UTF8Encoding(false));
}

// Printed, not recorded: the fixture stays byte-identical wherever this runs,
// and the run says which assemblies produced it.
Assembly encoder = typeof(LLSDxmlEncode2).Assembly;
Assembly packets = typeof(GetScriptRunningPacket).Assembly;
Console.WriteLine($"script-control: {digest}");
Console.WriteLine($"  LLSDxmlEncode2 {encoder.FullName} {encoder.GetCustomAttribute<AssemblyInformationalVersionAttribute>()?.InformationalVersion}");
Console.WriteLine($"  packet classes {packets.FullName} {packets.GetCustomAttribute<AssemblyInformationalVersionAttribute>()?.InformationalVersion}");
Console.WriteLine($"  runtime {Environment.Version}");

return 0;