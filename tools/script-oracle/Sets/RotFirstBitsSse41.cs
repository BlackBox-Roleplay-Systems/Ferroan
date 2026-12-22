// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// rot-first-bits-sse41.txt: the float32 bits of the twenty-five rotation cases
// (Q338), from direct calls to the pinned Phlox methods — no scene and no
// script. The recording's second line names the arithmetic path the bits were
// taken on: the pin's OpenMetaverse Vector3 and Quaternion branch on
// Sse41.IsSupported, so the tool keeps this committed file and skips its
// comparison on any host that answers the scalar path (`ArithmeticRecorded`).
// crates/ferroan-scripting/tests/expr_rot.rs matches the bits through the
// scheduled entry on Linux x86-64, in both builtin tables and again through
// run_quanta. The shared case table and recording body are in Program.cs, which
// the scalar sibling set uses too.

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class RotFirstBitsSse41Set : RecordingSet
    {
        public override string Name => "rot-first-bits-sse41";

        public override string Record(string revision, bool yengine) => RunRotFirstBits(revision);

        // The recording's bits belong to the host that answers the SSE4.1 path,
        // so the tool guards this file on any host that answers the other.
        public override bool ArithmeticRecorded => true;
    }
}