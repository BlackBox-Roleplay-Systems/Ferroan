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

string R(rotation r)
{
    return "<" + F(r.x) + "," + F(r.y) + "," + F(r.z) + "," + F(r.s) + ">";
}

string EL(list d, integer i)
{
    return "i" + (string)llList2Integer(d, i)
         + " f" + F(llList2Float(d, i))
         + " s[" + llList2String(d, i) + "]"
         + " v" + V(llList2Vector(d, i))
         + " r" + R(llList2Rot(d, i));
}

string LD(list d)
{
    string built = "n" + (string)llGetListLength(d);
    integer i = 0;
    for (i = 0; i < llGetListLength(d); i = i + 1)
    {
        built = built + " | " + EL(d, i);
    }
    return built;
}

string SET(integer mask, integer value)
{
    llSetObjectPermMask(mask, value);
    return (string)llGetObjectPermMask(mask);
}

default
{
    state_entry()
    {
        llSay(0, "bbox_group " + LD(llGetBoundingBox((key)"00000000-0000-0000-0000-000000007777")));
        llSay(0, "gcenter " + V(llGetGeometricCenter()));
        llSay(0, "details_name " + LD(llGetObjectDetails((key)"00000000-0000-0000-0000-000000007777", [OBJECT_NAME])));
        llSay(0, "details_pos " + LD(llGetObjectDetails((key)"00000000-0000-0000-0000-000000007777", [OBJECT_POS])));
        llSay(0, "details_rot " + LD(llGetObjectDetails((key)"00000000-0000-0000-0000-000000007777", [OBJECT_ROT])));
        llSay(0, "details_prim_equivalence " + LD(llGetObjectDetails((key)"00000000-0000-0000-0000-000000007777", [OBJECT_PRIM_EQUIVALENCE])));
        llSay(0, "details_root " + LD(llGetObjectDetails((key)"00000000-0000-0000-0000-000000007777", [OBJECT_ROOT])));
        llSay(0, "details_phantom " + LD(llGetObjectDetails((key)"00000000-0000-0000-0000-000000007777", [OBJECT_PHANTOM])));
        llSay(0, "details_temp_on_rez " + LD(llGetObjectDetails((key)"00000000-0000-0000-0000-000000007777", [OBJECT_TEMP_ON_REZ])));
        llSay(0, "mask_base " + (string)llGetObjectPermMask(MASK_BASE));
        llSay(0, "mask_owner " + (string)llGetObjectPermMask(MASK_OWNER));
        llSay(0, "mask_next " + (string)llGetObjectPermMask(MASK_NEXT));
    }
}
