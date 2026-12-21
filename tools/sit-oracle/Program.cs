// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// Ground truth for Q198a (P3.78a), the viewer-facing sit pipeline: the one
// AvatarSitResponse wire-layout fact the seated-cross capture cannot carry.
//
// The capture's response (fixtures/seated-cross/rider-home.cap) carries both
// camera offsets zero, so its bytes cannot show whether the eye offset
// precedes the at offset; a Ferroan round trip cannot show it either, because
// ferroan-protocol's encoder and decoder agree with each other whatever the
// order. The pinned C# settles it: with distinct non-zero offsets the eye
// floats land before the at floats — EYE_FIRST, the order
// message_template.msg 3624-3625 records, and the reverse of the assignment
// order LLClientView.SendSitResponse (3498-3513) uses, the trap this record
// has carried since the first round.
//
// The writer is AvatarSitResponsePacket.ToBytes(), the exact method
// LLUDPServer.SendPacket 705 calls for an unsplit packet, from the
// UtopiaSkye.OpenMetaverse 1.2.9 package the pin references. ToBytes returns
// the whole datagram with the payload in its unzero-coded form under the
// coded flag bit: the 6-byte header (flags 0xC0 = ZEROCODED|RELIABLE, the
// sequence, the extra-header length), the message number 21 ("High 21" in
// the template) and the 66-byte template body. The send layer zero-codes the
// payload when the coded form is not longer — which is what the capture
// keeps: a 20-byte datagram whose zero-decoded payload is the same 66-byte
// body with both offsets zero (docs/found/Q198a.md records the probe and the
// comparison).
//
// Every layout fact asserted below was read from this program's runs against
// the pinned package on 2026-12-11. After a pin move that touches
// OpenMetaverse or the sit packets, re-run it and record what changed rather
// than editing the numbers to match.
//
//   pin (cited, not copied)
//     OpenSim/Framework/LLClientView.cs      SendSitResponse    3498-3513
//     OpenSim/Framework/LLUDPServer.cs       SendPacket         705
//     message_template.msg                   AvatarSitResponse  3612-3628
//         (the pin's template; Ferroan's copy is vendored at
//          crates/ferroan-protocol/message_template.msg)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a

using System;
using System.Linq;
using OpenMetaverse;
using OpenMetaverse.Packets;

// The gate runs this as `cargo xtask sit-oracle verify`, which passes
// `verify <fixtures directory> --revision <40 hex>`; the directory is unused
// (the recorded facts are the assertions below, and docs/found/Q198a.md
// carries the offsets). The revision is echoed so the CI log names the pin
// the layout was checked against. A manual `dotnet run` with no arguments
// still works and says so.
if (args.Length == 0)
{
    Console.WriteLine(
        "sit-oracle: manual run with no revision recorded; the gate is `cargo xtask sit-oracle verify`");
}
else if (args.Length != 4 || args[0] != "verify" || args[2] != "--revision"
    || args[3].Length != 40 || !args[3].All(Uri.IsHexDigit))
{
    Console.Error.WriteLine("usage: SitOracle verify <directory> --revision <40 hex>");
    return 1;
}
else
{
    Console.WriteLine($"sit-oracle: verifying the AvatarSitResponse layout against pin {args[3]}");
}

// Distinct non-zero values so each field's bytes are findable. The id's
// groups are byte-palindromic, so the id assertion fixes the layout but not
// the UUID's endianness; the capture's own id is redacted.
var eye = new Vector3(11f, 12f, 13f);
var at = new Vector3(21f, 22f, 23f);
var sitPos = new Vector3(1.5f, 2.5f, 3.5f);
var sitRot = new Quaternion(0.1f, 0.2f, 0.3f, 0.9f);
var id = UUID.Parse("11111111-2222-3333-4444-555555555555");

var packet = new AvatarSitResponsePacket
{
    SitObject = new AvatarSitResponsePacket.SitObjectBlock { ID = id },
    SitTransform = new AvatarSitResponsePacket.SitTransformBlock
    {
        AutoPilot = true,
        SitPosition = sitPos,
        SitRotation = sitRot,
        CameraEyeOffset = eye,
        CameraAtOffset = at,
        ForceMouselook = true,
    },
};

byte[] bytes = packet.ToBytes();
Console.WriteLine("len=" + bytes.Length + "  packet Length prop: " + packet.Length);
Console.WriteLine(Convert.ToHexString(bytes));

// Locate the three floats of each vector, little-endian.
static int Find(byte[] b, float v, int from)
{
    var pat = BitConverter.GetBytes(v);
    for (int i = from; i + 4 <= b.Length; i++)
        if (b[i] == pat[0] && b[i + 1] == pat[1] && b[i + 2] == pat[2] && b[i + 3] == pat[3])
            return i;
    return -1;
}

int e0 = Find(bytes, 11f, 0), e1 = Find(bytes, 12f, e0 + 1), e2 = Find(bytes, 13f, e1 + 1);
int a0 = Find(bytes, 21f, 0), a1 = Find(bytes, 22f, a0 + 1), a2 = Find(bytes, 23f, a1 + 1);
Console.WriteLine($"eye at {e0},{e1},{e2}  at at {a0},{a1},{a2}  order: {(e0 < a0 ? "EYE_FIRST" : "AT_FIRST")}");
int p0 = Find(bytes, 1.5f, 0), p1 = Find(bytes, 2.5f, p0 + 1), p2 = Find(bytes, 3.5f, p1 + 1);
Console.WriteLine($"sit position at {p0},{p1},{p2}");
double norm = Math.Sqrt(0.1 * 0.1 + 0.2 * 0.2 + 0.3 * 0.3 + 0.9 * 0.9);
int rx = Find(bytes, 0.1f, 0), ry = Find(bytes, 0.2f, 0), rz = Find(bytes, 0.3f, 0), rw = Find(bytes, 0.9f, 0);
Console.WriteLine($"stored quaternion floats raw: x at {rx} y at {ry} z at {rz} w at {rw}");

int failures = 0;
void Check(string what, bool ok, string detail)
{
    Console.WriteLine($"{(ok ? "ok  " : "FAIL")} {what}: {detail}");
    if (!ok) failures++;
}

float F(int off) => BitConverter.ToSingle(bytes, off);

// The framing: header, message number, then the 66-byte template body.
Check("total length", bytes.Length == 73, $"{bytes.Length} bytes (6 header + 1 message number + 66 body)");
Check("packet Length property", packet.Length == 73, $"{packet.Length}");
Check("flags byte", bytes[0] == 0xC0, $"0x{bytes[0]:X2} (ZEROCODED|RELIABLE, the capture's flag byte)");
Check("sequence", bytes[1] == 0 && bytes[2] == 0 && bytes[3] == 0 && bytes[4] == 0, "the packet is built unsequenced");
Check("extra-header length", bytes[5] == 0, $"{bytes[5]}");
Check("message number", bytes[6] == 0x15, $"{bytes[6]} (the template's \"High 21\")");

// The body, in the template's field order (message_template.msg 3616-3626).
byte[] body = bytes[7..];
Check("body length", body.Length == 66, $"{body.Length} (the capture's zero-decoded body)");
// The id's wire bytes. The test id's groups are byte-palindromic, so the
// literal fixes the layout but not the UUID's endianness; a literal expected
// value is the stronger assertion anyway.
var idWire = new byte[]
{
    0x11, 0x11, 0x11, 0x11, 0x22, 0x22, 0x33, 0x33,
    0x44, 0x44, 0x55, 0x55, 0x55, 0x55, 0x55, 0x55,
};
Check("sit object id", body.AsSpan(0, 16).SequenceEqual(idWire), "the test id's bytes, first");
Check("autopilot", body[16] == 1, $"{body[16]}");
Check("sit position slot", (p0, p1, p2) == (24, 28, 32), $"floats at {p0},{p1},{p2}");
Check("sit position values", F(24) == 1.5f && F(28) == 2.5f && F(32) == 3.5f, $"{F(24)}, {F(28)}, {F(32)}");

// The finding: the eye floats land before the at floats.
Check("eye floats", (e0, e1, e2) == (48, 52, 56), $"CameraEyeOffset at {e0},{e1},{e2}");
Check("eye values", F(48) == 11f && F(52) == 12f && F(56) == 13f, $"{F(48)}, {F(52)}, {F(56)}");
Check("at floats", (a0, a1, a2) == (60, 64, 68), $"CameraAtOffset at {a0},{a1},{a2}");
Check("at values", F(60) == 21f && F(64) == 22f && F(68) == 23f, $"{F(60)}, {F(64)}, {F(68)}");
Check("order", e0 >= 0 && a0 >= 0 && e0 < a0, e0 < a0 ? "EYE_FIRST" : "AT_FIRST");

// The quaternion packing the ferroan-protocol quat() reader documents: the
// stored components are normalized by the full norm (w included) and w is
// reconstructed, so the stored floats are absent and the packed ones sit in
// the SitRotation slot.
Check("quaternion stored floats absent", (rx, ry, rz, rw) == (-1, -1, -1, -1), $"raw at {rx},{ry},{rz},{rw}");
Check("quaternion packed", Math.Abs(F(36) - 0.1 / norm) < 1e-6 && Math.Abs(F(40) - 0.2 / norm) < 1e-6
        && Math.Abs(F(44) - 0.3 / norm) < 1e-6,
        $"{F(36)}, {F(40)}, {F(44)} against {0.1 / norm}, {0.2 / norm}, {0.3 / norm}");
Check("force mouselook", body[65] == 1, $"{body[65]}");

Console.WriteLine(failures == 0 ? "SIT ORACLE PASS" : $"SIT ORACLE FAIL ({failures})");
return failures == 0 ? 0 : 1;
