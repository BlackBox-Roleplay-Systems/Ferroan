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

string Q(rotation q)
{
    return "<" + F(q.x) + "," + F(q.y) + "," + F(q.z) + "," + F(q.s) + ">";
}

string R(list l)
{
    integer n = llGetListLength(l);
    string s = (string)n;
    integer i = 0;
    integer t = 0;
    while (i < n)
    {
        t = llGetListEntryType(l, i);
        s = s + "|" + (string)t + ":";
        if (t == 1) s = s + (string)llList2Integer(l, i);
        else if (t == 2) s = s + F(llList2Float(l, i));
        else if (t == 5) s = s + V(llList2Vector(l, i));
        else if (t == 6) s = s + Q(llList2Rot(l, i));
        else s = s + llList2String(l, i);
        i = i + 1;
    }
    return s;
}

string R1(integer c)
{
    return R(llGetPrimitiveParams([c]));
}

string R3(list r)
{
    return R(llGetPrimitiveParams(r));
}

string RL(integer l, list r)
{
    return R(llGetLinkPrimitiveParams(l, r));
}

string WI(integer c, integer v)
{
    llSetPrimitiveParams([c, v]);
    return R1(c);
}

string WM(integer mask, float d, float f, float r, float g)
{
    llSetPrimitiveParams([31, mask, d, f, r, g]);
    return R(llGetPhysicsMaterial());
}

string HM(float h)
{
    llSetPrimitiveParams([52, h]);
    return R1(52);
}

string ST(integer a, vector o, rotation q)
{
    llSetPrimitiveParams([41, a, o, q]);
    return R3([41]);
}

string DM(float d, integer t)
{
    llSetPrimitiveParams([51, d, t]);
    return R3([51]);
}

string DMNan()
{
    llSetPrimitiveParams([51, llSqrt(-1.0), 0]);
    return R3([51]);
}

string OM(vector a, float s, float g)
{
    llSetPrimitiveParams([32, a, s, g]);
    return R3([32]);
}

string CS(string k, float v)
{
    llSetPrimitiveParams([53, k, v]);
    return R3([53]);
}

string BadOmegaStr()
{
    llSetPrimitiveParams([32, "x", 1.0, 1.0]);
    return R3([32]);
}

string BadCollisionSoundNum()
{
    llSetPrimitiveParams([53, 5.0, 0.5]);
    return R3([53]);
}

string AllThree()
{
    llSetPrimitiveParams([3, 1, 4, 0, 5, 0]);
    return R3([3, 4, 5]);
}

string BadFlagStr()
{
    llSetPrimitiveParams([39, "x"]);
    return R1(39);
}

string BadShapeStr()
{
    llSetPrimitiveParams([30, "x"]);
    return R1(30);
}

string BadClickStr()
{
    llSetPrimitiveParams([43, "x"]);
    return R1(43);
}

string BadSitTargetVec()
{
    llSetPrimitiveParams([41, 1, "not a vector", <0.0, 0.0, 0.0, 1.0>]);
    return R3([41]);
}

string BadDamageStr()
{
    llSetPrimitiveParams([51, "5.0", 0]);
    return R3([51]);
}

string BadDamageType()
{
    llSetPrimitiveParams([51, 5.0, "x"]);
    return R3([51]);
}

string BadMaterialStr()
{
    llSetPrimitiveParams([31, 15, "x", 0.4, 0.6, 1.5]);
    return R(llGetPhysicsMaterial());
}

string AppliedBefore()
{
    llSetPrimitiveParams([39, 1, 40, "x", 43, 3]);
    return R1(39) + " / " + R1(40) + " / " + R1(43);
}

string StopNonInt()
{
    llSetPrimitiveParams([<1.0, 0.0, 0.0>, 39, 1]);
    return R1(39);
}

string StopUnknownAfter()
{
    llSetPrimitiveParams([39, 1, 8888, 43, 3]);
    return R1(39) + " / " + R1(43);
}

string LinkSet()
{
    llSetLinkPrimitiveParams(-1, [39, 1, 50, 48]);
    return R1(39) + " / " + R1(50);
}

string LinkChild()
{
    llSetLinkPrimitiveParams(2, [39, 0, 41, 1, <0.0, 1.0, 0.0>, <0.0, 0.0, 0.0, 1.0>]);
    return RL(2, [39, 41]) + " / " + R1(39);
}

string LinkChildShape()
{
    llSetLinkPrimitiveParams(2, [30, 1]);
    return RL(2, [30]);
}

string LinkSetShape()
{
    llSetLinkPrimitiveParams(-1, [30, 2]);
    return R1(30) + " / " + RL(2, [30]);
}

string LinkOmega()
{
    llSetLinkPrimitiveParams(-1, [32, <0.0, 1.0, 0.0>, 1.0, 2.0]);
    return R3([32]) + " / " + RL(2, [32]);
}

string LinkCollision()
{
    llSetLinkPrimitiveParams(-1, [53, "9b1d5f3e-2a47-4c81-9d0e-6f2a7c4b1e35", 0.25]);
    return R3([53]) + " / " + RL(2, [53]);
}

default
{
    state_entry()
    {
        llSay(0, "read-3 " + R1(3));
        llSay(0, "read-4 " + R1(4));
        llSay(0, "read-5 " + R1(5));
        llSay(0, "read-24 " + R1(24));
        llSay(0, "read-30 " + R1(30));
        llSay(0, "read-31 " + R1(31));
        llSay(0, "read-32 " + R3([32]));
        llSay(0, "read-39 " + R1(39));
        llSay(0, "read-40 " + R1(40));
        llSay(0, "read-41 " + R3([41]));
        llSay(0, "read-43 " + R1(43));
        llSay(0, "read-50 " + R1(50));
        llSay(0, "read-51 " + R3([51]));
        llSay(0, "read-52 " + R1(52));
        llSay(0, "read-53 " + R3([53]));
        llSay(0, "w-3-on " + WI(3, 1));
        llSay(0, "w-3-off " + WI(3, 0));
        llSay(0, "w-4-on " + WI(4, 1));
        llSay(0, "w-5-on " + WI(5, 1));
        llSay(0, "w-3-on-again " + WI(3, 1));
        llSay(0, "w-all-three " + AllThree());
        llSay(0, "w-24 " + WI(24, 1));
        llSay(0, "w-52 " + HM(0.75));
        llSay(0, "w-30-convex " + WI(30, 2));
        llSay(0, "w-30-prim " + WI(30, 0));
        llSay(0, "w-30-none " + WI(30, 1));
        llSay(0, "w-30-unchanged " + WI(30, 0));
        llSay(0, "w-31-all " + WM(15, 1.25, 0.375, 0.625, 1.5));
        llSay(0, "w-31-friction " + WM(4, 9.0, 0.25, 0.125, 0.5));
        llSay(0, "w-39-on " + WI(39, 1));
        llSay(0, "w-40-on " + WI(40, 1));
        llSay(0, "w-50-bits " + WI(50, 48));
        llSay(0, "w-50-clear " + WI(50, 0));
        llSay(0, "w-43-touch " + WI(43, 1));
        llSay(0, "w-43-pay " + WI(43, 3));
        llSay(0, "w-43-drag " + WI(43, 4));
        llSay(0, "st-set " + ST(1, <0.5, 0.0, 0.25>, <0.0, 0.0, 0.70710678, 0.70710678>));
        llSay(0, "st-clear " + ST(0, <0.5, 0.0, 0.25>, <0.0, 0.0, 0.70710678, 0.70710678>));
        llSay(0, "st-zero-active " + ST(1, <0.0, 0.0, 0.0>, <0.0, 0.0, 0.0, 0.0>));
        llSay(0, "st-clamp " + ST(1, <400.0, -400.0, 350.0>, <0.0, 0.0, 0.0, 1.0>));
        llSay(0, "st-short-rot " + ST(1, <0.5, 0.0, 0.25>, <0.0001, 0.0, 0.0, 0.0>));
        llSay(0, "dm-set " + DM(25.0, 0));
        llSay(0, "dm-high " + DM(250.0, 0));
        llSay(0, "dm-low " + DM(-5.0, 0));
        llSay(0, "dm-int " + DM(3, 0));
        llSay(0, "dm-nan " + DMNan());
        llSay(0, "om-unit " + OM(<0.0, 0.0, 1.0>, 2.0, 3.0));
        llSay(0, "om-long-axis " + OM(<3.0, 0.0, 0.0>, 2.0, 0.5));
        llSay(0, "om-neg-rate " + OM(<0.0, 0.0, 1.0>, -2.0, 0.5));
        llSay(0, "om-stop " + OM(<1.0, 0.0, 0.0>, 5.0, 0.0));
        llSay(0, "cs-key " + CS("9b1d5f3e-2a47-4c81-9d0e-6f2a7c4b1e35", 0.5));
        llSay(0, "cs-zero " + CS("00000000-0000-0000-0000-000000000000", 0.0));
        llSay(0, "cs-suppress " + CS("", 1.0));
        llSay(0, "cs-clamp " + CS("9b1d5f3e-2a47-4c81-9d0e-6f2a7c4b1e35", 5.0));
        llSay(0, "bad-flag-str " + BadFlagStr());
        llSay(0, "bad-shape-str " + BadShapeStr());
        llSay(0, "bad-click-str " + BadClickStr());
        llSay(0, "bad-sittarget-vec " + BadSitTargetVec());
        llSay(0, "bad-damage-str " + BadDamageStr());
        llSay(0, "bad-damage-type " + BadDamageType());
        llSay(0, "bad-material-str " + BadMaterialStr());
        llSay(0, "bad-omega-str " + BadOmegaStr());
        llSay(0, "bad-cs-num " + BadCollisionSoundNum());
        llSay(0, "applied-before " + AppliedBefore());
        llSay(0, "stop-nonint " + StopNonInt());
        llSay(0, "stop-unknown " + StopUnknownAfter());
        llSay(0, "link-set " + LinkSet());
        llSay(0, "link-child " + LinkChild());
        llSay(0, "link-child-shape " + LinkChildShape());
        llSay(0, "link-set-shape " + LinkSetShape());
        llSay(0, "link-omega " + LinkOmega());
        llSay(0, "link-collision " + LinkCollision());
    }
}
