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

string SP(vector v)
{
    llSetPos(v);
    return V(llGetPos());
}

string SR(vector v)
{
    integer r = llSetRegionPos(v);
    return (string)r + " " + V(llGetPos());
}

string SLR(rotation r)
{
    llSetLocalRot(r);
    return (string)llGetLocalRot();
}

string SRot(rotation r)
{
    llSetRot(r);
    return "set";
}

default
{
    state_entry()
    {
        llSay(0, "get_pos " + V(llGetPos()));
        llSay(0, "get_local_pos " + V(llGetLocalPos()));
        llSay(0, "get_root_pos " + V(llGetRootPosition()));
        llSay(0, "get_rot " + (string)llGetRot());
        llSay(0, "get_local_rot " + (string)llGetLocalRot());
        llSay(0, "get_root_rot " + (string)llGetRootRotation());
        llSay(0, "set_pos_short " + SP(<120, 128, 30>));
        llSay(0, "set_pos_over_cap " + SP(<150, 168, 30>));
        llSay(0, "set_region_in " + SR(<100, 100, 25>));
        llSay(0, "set_region_off " + SR(<300, 100, 25>));
        llSay(0, "set_region_past_edge " + SR(<260, 100, 25>));
        llSay(0, "set_region_under " + SR(<100, 100, 5>));
        llSay(0, "set_region_just_under " + SR(<100, 100, 19.95>));
        llSay(0, "set_local_rot " + SLR(<3, 0, 0, 4>));
        llSay(0, "set_rot " + SRot(<0, 0, 2, 2>));
    }
}
