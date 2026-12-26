// Q482 (P4.G9.8): the agent-rotation recording script. One source for
// every section; the section's grant state is what moves the answers. The
// F formatter is the exact-float text every float row uses (sign, 24-bit
// significand, power of two), and QR writes a rotation's four components
// through it — the engine's quaternion holds floats, so the text is the
// stored bits, and (string) of a float alone prints seven digits.
string F(float f)
{
    if (f != f) return "nan";
    string s = "+";
    if (f < 0.0)
    {
        s = "-";
        f = -f;
    }
    else if (f == 0.0)
    {
        if (llAtan2(0.0, f) > 1.0) s = "-";
        return s + "0";
    }
    if (f - f != 0.0) return s + "inf";
    integer e = 0;
    while (f >= 2.0)
    {
        f = f / 2.0;
        e = e + 1;
    }
    while (f < 1.0)
    {
        f = f * 2.0;
        e = e - 1;
    }
    return s + (string)((integer)(f * 8388608.0)) + "p" + (string)(e - 23);
}

string V(vector v)
{
    return "<" + F(v.x) + "," + F(v.y) + "," + F(v.z) + ">";
}

string QR(rotation r)
{
    return "<" + F(r.x) + "," + F(r.y) + "," + F(r.z) + "," + F(r.s) + ">";
}

// The parameter is not named state: the grammar's lexer takes 'state'
// as a keyword, and an identifier spelled like it is a compile refusal
// (the animation set's pin fact).
default
{
    state_entry()
    {
        // The baseline read: the granter's rotation at run start — the
        // seated sections' baseline, the unseated ones' identity.
        llSay(0, "r0 " + QR(llGetAgentRot()));
        // The absolute write and its read-back: a 90-degree turn about X.
        llSetAgentRot(<0.70710678, 0.0, 0.0, 0.70710678>, 0);
        llSay(0, "r1 " + QR(llGetAgentRot()));
        // The order case: relative to the stored 90-about-X, a
        // 90-about-Y argument. The pin multiplies sp.Rotation * rot, and
        // the two orders differ in the Z sign (measured on the pinned
        // assembly): a reversed port reads the other Z here.
        llSetAgentRot(<0.0, 0.70710678, 0.0, 0.70710678>, 1);
        llSay(0, "r2 " + QR(llGetAgentRot()));
        // The short-circuit band: a W above the pin's 0.999999f
        // threshold, stored absolutely, then a relative multiply whose
        // product the operator's identity arm answers with the argument —
        // exactly 0.3/0.4/0/0.8, where a short-circuit-less multiply
        // lands 0.29999979 in the X.
        llSetAgentRot(<0.0, 0.0, 0.0, 0.9999994>, 0);
        llSay(0, "r3 " + QR(llGetAgentRot()));
        llSetAgentRot(<0.3, 0.4, 0.0, 0.8>, 1);
        llSay(0, "r4 " + QR(llGetAgentRot()));
        // The setter's refusals, each keeping the previous value: the
        // zero rotation, a 1e-4 (squared length 1e-8 under the 1e-6
        // bound), an infinite component (1e38 * 1e38), and 0.0009
        // (8.1e-7 under the bound) — against the accepted 0.001
        // (1.0000001e-6 over it) between the last two.
        llSetAgentRot(<0.0, 0.0, 0.0, 0.0>, 0);
        llSay(0, "r5 " + QR(llGetAgentRot()));
        llSetAgentRot(<1e-4, 0.0, 0.0, 0.0>, 0);
        llSay(0, "r6 " + QR(llGetAgentRot()));
        llSetAgentRot(<0.0, 0.0, 0.0, 0.001>, 0);
        llSay(0, "r7 " + QR(llGetAgentRot()));
        llSetAgentRot(<0.0, 0.0, 0.0, 0.0009>, 0);
        llSay(0, "r8 " + QR(llGetAgentRot()));
        float big = 1e38 * 1e38;
        llSetAgentRot(<big, 0.0, 0.0, 0.0>, 0);
        llSay(0, "r9 " + QR(llGetAgentRot()));
        // The huge-but-finite store and the relative product that
        // overflows it: 3e38 is finite and its squared length overflows
        // to infinity, which still passes the setter's >= 1e-6, so the
        // absolute write lands; the relative multiply of two 3e38
        // rotations has infinite components (2.7e38 + 2.7e38 over the
        // f32 range) and is refused, keeping the stored value.
        llSetAgentRot(<3e38, 0.0, 0.0, 0.9>, 0);
        llSay(0, "r10 " + QR(llGetAgentRot()));
        llSetAgentRot(<3e38, 0.0, 0.0, 0.9>, 1);
        llSay(0, "r11 " + QR(llGetAgentRot()));
        llSay(0, "done");
    }
}
