// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// rot-first-bits-scalar.txt: the float32 bits of the twenty-five rotation cases
// (Q338) on the scalar arithmetic path, from direct calls to the pinned Phlox
// methods — no scene and no script. The pin's OpenMetaverse Vector3 and
// Quaternion branch on Sse41.IsSupported, so the tool keeps this committed file
// and skips its comparison on any host that answers the SSE4.1 path
// (`ArithmeticRecorded`). The scalar recording was taken under
// qemu-x86_64-static -cpu core2duo, which answers Sse41.IsSupported false the
// way an SSE4.1-less host does; docs/found/Q338.md records the run.
// crates/ferroan-scripting/tests/expr_rot_scalar.rs forces the scalar branch
// through force_rotation_arithmetic and matches this file, so one host exercises
// both paths. The shared case table and recording body are in Program.cs, which
// the SSE4.1 sibling set uses too.

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class RotFirstBitsScalarSet : RecordingSet
    {
        public override string Name => "rot-first-bits-scalar";

        public override string Record(string revision, bool yengine) => RunRotFirstBits(revision);

        // The recording's bits belong to the host that answers the scalar path,
        // so the tool guards this file on any host that answers the other.
        public override bool ArithmeticRecorded => true;
    }
}