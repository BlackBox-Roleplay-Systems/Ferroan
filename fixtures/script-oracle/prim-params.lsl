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

string RScale()
{
    return V(llGetScale());
}

string RPos()
{
    return V(llGetPos());
}

string RLocalPos()
{
    return V(llGetLocalPos());
}

string RRot()
{
    return (string)llGetRot();
}

string RLocalRot()
{
    return (string)llGetLocalRot();
}

string GetName()
{
    return llList2String(llGetPrimitiveParams([27]), 0);
}

string GetDesc()
{
    return llList2String(llGetPrimitiveParams([28]), 0);
}

string GP(list r)
{
    return R(llGetPrimitiveParams(r));
}

string RLink(integer l, list r)
{
    return R(llGetLinkPrimitiveParams(l, r));
}

string WSize(vector s)
{
    llSetPrimitiveParams([7, s]);
    return RScale();
}

string WPos(vector p)
{
    llSetPrimitiveParams([6, p]);
    return RPos() + " " + RLocalPos();
}

string WPosLocal(vector p)
{
    llSetPrimitiveParams([33, p]);
    return RLocalPos() + " " + RPos();
}

string WRot(rotation r)
{
    llSetPrimitiveParams([8, r]);
    return RRot();
}

string WRotLocal(rotation r)
{
    llSetPrimitiveParams([29, r]);
    return RLocalRot();
}

string WName(string n)
{
    llSetPrimitiveParams([27, n]);
    return GetName();
}

string WDesc(string d)
{
    llSetPrimitiveParams([28, d]);
    return GetDesc();
}

string WText(string t, vector c, float a)
{
    llSetPrimitiveParams([26, t, c, a]);
    return GP([26]);
}

string WLink(integer l, list r)
{
    llSetLinkPrimitiveParams(l, r);
    return RScale() + " " + RPos() + " " + GetName();
}

string WLinkFast(integer l, list r)
{
    llSetLinkPrimitiveParamsFast(l, r);
    return RScale() + " " + RPos() + " " + GetName();
}

string TextAlphaStr()
{
    llSetPrimitiveParams([26, "StrAlpha", <1.0,1.0,1.0>, "0.5"]);
    return GP([26]);
}

string TextAlphaBad()
{
    llSetPrimitiveParams([26, "BadAlpha", <1.0,1.0,1.0>, "abc"]);
    return GP([26]);
}

string TextColorBad()
{
    llSetPrimitiveParams([26, "BadColor", 5, 0.5]);
    return GP([26]);
}

string TextInt()
{
    llSetPrimitiveParams([26, 42, <1.0,1.0,1.0>, 0.5]);
    return GP([26]);
}

string StopMissing()
{
    llSetPrimitiveParams([27, "StopName", 28]);
    return GetName() + " / " + GetDesc();
}

string StopNonInt()
{
    llSetPrimitiveParams([<1.0,0.0,0.0>, 27, "NeverName"]);
    return GetName();
}

string StopUnknown()
{
    llSetPrimitiveParams([9999, 27, "NeverName2"]);
    return GetName();
}

string StopUnknownAfter()
{
    llSetPrimitiveParams([7, <0.125,0.25,0.5>, 8888, 27, "NeverName3"]);
    return RScale() + " / " + GetName();
}

string StopBadTarget()
{
    llSetPrimitiveParams([34, <1.0,0.0,0.0>, 27, "NeverName4"]);
    return GetName();
}

string LinkTargetMid()
{
    llSetLinkPrimitiveParams(-1, [7, <0.5,0.5,0.5>, 34, 2, 6, <6.0,0.0,0.0>]);
    return RScale() + " " + RPos() + " " + RLink(2, [33, 29]);
}

string ChildCap()
{
    llSetLinkPrimitiveParams(2, [6, <300.0,0.0,0.0>]);
    return RLink(2, [33]);
}

default
{
    state_entry()
    {
        llSay(0, "scale_initial " + RScale());
        llSay(0, "pos_initial " + RPos() + " " + RLocalPos());
        llSay(0, "rot_initial " + RRot() + " " + RLocalRot());
        llSay(0, "name_initial " + GetName());
        llSay(0, "desc_initial " + GetDesc());
        llSay(0, "text_initial " + GP([26]));
        llSay(0, "get_size " + GP([7]));
        llSay(0, "get_pos_pair " + GP([6, 33]));
        llSay(0, "get_rot_pair " + GP([8, 29]));
        llSay(0, "get_ordered " + GP([7, 27]));
        llSay(0, "get_all " + GP([7, 6, 33, 8, 29, 26, 27, 28]));
        llSay(0, "get_unknown_rule " + GP([9999]));
        llSay(0, "get_noninteger_rule " + GP([<1.0,0.0,0.0>, 7]));
        llSay(0, "get_link_target " + R(llGetLinkPrimitiveParams(-1, [7, 34, 2, 6])));
        llSay(0, "set_size " + WSize(<0.25,0.5,0.75>));
        llSay(0, "set_size_clamp " + WSize(<0.001,100.0,0.5>));
        llSay(0, "set_pos " + WPos(<130.0,128.0,30.0>));
        llSay(0, "set_pos_cap " + WPos(<150.0,128.0,30.0>));
        llSay(0, "set_pos_local " + WPosLocal(<141.0,128.0,30.0>));
        llSay(0, "set_rot " + WRot(<0.0,0.0,0.70710678,0.70710678>));
        llSay(0, "set_rot_nonunit " + WRot(<0.0,2.0,0.0,0.0>));
        llSay(0, "set_rot_local " + WRotLocal(<0.0,0.0,0.70710678,0.70710678>));
        llSay(0, "set_rot_local_nonunit " + WRotLocal(<0.0,0.0,2.0,2.0>));
        llSay(0, "set_name " + WName("PPName"));
        llSay(0, "set_name_cap " + WName("0123456789012345678901234567890123456789012345678901234567890123456789"));
        llSay(0, "set_name_mb " + WName("éééééééééééééééééééééééééééééééééééééééé"));
        llSay(0, "set_desc " + WDesc("PPDesc"));
        llSay(0, "set_desc_cap " + WDesc("éééééééééééééééééééééééééééééééééééééééééééééééééééééééééééé名名名名名名名名名名"));
        llSay(0, "set_text " + WText("PPText", <1.0,0.5,0.25>, 0.75));
        llSay(0, "set_text_clamp " + WText("clamped", <2.0,-1.0,0.5>, 1.5));
        llSay(0, "set_text_cap " + WText("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaéééééééééééééééééééééééééééééééééééééééé名名名名名名名名名名名名名名名名名名名名名名名名名名名名名名名名名名名名名名名名", <1.0,1.0,1.0>, 1.0));
        llSay(0, "set_text_alpha_string " + TextAlphaStr());
        llSay(0, "set_text_alpha_bad " + TextAlphaBad());
        llSay(0, "set_text_color_bad " + TextColorBad());
        llSay(0, "set_text_int " + TextInt());
        llSay(0, "stop_missing_arg " + StopMissing());
        llSay(0, "stop_noninteger_rule " + StopNonInt());
        llSay(0, "stop_unknown_rule " + StopUnknown());
        llSay(0, "stop_unknown_after " + StopUnknownAfter());
        llSay(0, "stop_bad_target " + StopBadTarget());
        llSay(0, "link_target_mid " + LinkTargetMid());
        llSay(0, "link_root " + WLink(1, [7, <0.75,0.25,0.125>]));
        llSay(0, "link_this " + WLink(-4, [27, "ThisName"]));
        llSay(0, "link_children " + WLink(-3, [7, <0.1,0.2,0.3>]));
        llSay(0, "link_others " + WLink(-2, [7, <0.4,0.4,0.4>]));
        llSay(0, "link_past " + WLink(99, [7, <0.9,0.9,0.9>]));
        llSay(0, "child_cap " + ChildCap());
        llSay(0, "fast_form " + WLinkFast(-1, [7, <0.375,0.625,0.375>]));
        llSay(0, "nonfast_form " + WLink(-1, [7, <0.625,0.375,0.625>]));
        llSay(0, "final_text " + GP([26]));
        llSay(0, "final_all " + GP([7, 6, 33, 8, 29, 26, 27, 28]));
    }
}
