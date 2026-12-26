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

string dumpS(list l)
{
    string s = "";
    integer n = llGetListLength(l);
    integer i;
    for (i = 0; i < n; i++)
    {
        if (i > 0) s += "|";
        s += llList2String(l, i);
    }
    return s;
}

default
{
    state_entry()
    {
        llSay(0, "info_standing " + (string)llGetAgentInfo("00000000-0000-0000-0000-000004830001"));
        llSay(0, "info_flying " + (string)llGetAgentInfo("00000000-0000-0000-0000-000004830002"));
        llSay(0, "info_sitting " + (string)llGetAgentInfo("00000000-0000-0000-0000-000004830003"));
        llSay(0, "info_on_object " + (string)llGetAgentInfo("00000000-0000-0000-0000-000004830107"));
        llSay(0, "info_typing " + (string)llGetAgentInfo("00000000-0000-0000-0000-000004830101"));
        llSay(0, "info_busy " + (string)llGetAgentInfo("00000000-0000-0000-0000-000004830102"));
        llSay(0, "info_walk " + (string)llGetAgentInfo("00000000-0000-0000-0000-000004830103"));
        llSay(0, "info_crouch " + (string)llGetAgentInfo("00000000-0000-0000-0000-000004830104"));
        llSay(0, "info_crouchwalk " + (string)llGetAgentInfo("00000000-0000-0000-0000-000004830105"));
        llSay(0, "info_child " + (string)llGetAgentInfo("00000000-0000-0000-0000-000004830006"));
        llSay(0, "info_absent " + (string)llGetAgentInfo("00000000-0000-0000-0000-00000483000c"));
        llSay(0, "info_unparsable " + (string)llGetAgentInfo("not a key"));
        llSay(0, "size_standing " + V(llGetAgentSize("00000000-0000-0000-0000-000004830001")));
        llSay(0, "size_absent " + V(llGetAgentSize("00000000-0000-0000-0000-00000483000c")));
        llSay(0, "size_unparsable " + V(llGetAgentSize("not a key")));
        llSay(0, "language_standing " + "[" + llGetAgentLanguage("00000000-0000-0000-0000-000004830001") + "]");
        llSay(0, "language_absent " + "[" + llGetAgentLanguage("00000000-0000-0000-0000-00000483000c") + "]");
        llSay(0, "visual_standing " + dumpS(llGetVisualParams("00000000-0000-0000-0000-000004830001", [0, 1, 2, 3, 9, 255])));
        llSay(0, "visual_absent " + dumpS(llGetVisualParams("00000000-0000-0000-0000-00000483000c", [0])));
        llSay(0, "visual_unparsable " + dumpS(llGetVisualParams("not a key", [0])));
        llSay(0, "visual_index_casts " + dumpS(llGetVisualParams("00000000-0000-0000-0000-000004830001", ["2", "+3", "0x0", "0X2", "0x", "-3", "abc", "", "99999999999", 1.5, -0.5, 2147483648.0, <1, 2, 3>])));
        llSay(0, "friend " + (string)llIsFriend("00000000-0000-0000-0000-00000483000a"));
        llSay(0, "friend_nx " + (string)llIsFriend("00000000-0000-0000-0000-00000483000b"));
        llSay(0, "friend_zero " + (string)llIsFriend("00000000-0000-0000-0000-000000000000"));
        llSay(0, "friend_unparsable " + (string)llIsFriend("not a key"));
        llSay(0, "list_region " + dumpS(llGetAgentList(4, [])));
        llSay(0, "list_parcel " + dumpS(llGetAgentList(1, [])));
        llSay(0, "list_parcel_owner " + dumpS(llGetAgentList(2, [])));
        llSay(0, "list_invalid " + dumpS(llGetAgentList(3, [])));
        llSay(0, "list_region_excludenpc " + dumpS(llGetAgentList(67108868, [])));
        llSay(0, "list_parcel_excludenpc " + dumpS(llGetAgentList(67108865, [])));
        llSay(0, "list_region_options " + dumpS(llGetAgentList(4, ["ignored"])));
    }
}
