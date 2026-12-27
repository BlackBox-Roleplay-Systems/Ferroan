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

string WR(list w, list r)
{
    llSetPrimitiveParams(w);
    return R(llGetPrimitiveParams(r));
}

string WSliceBox(vector s)
{
    llSetPrimitiveParams([9, 0, 0, <0.5,0.5,0.5>, 0.0, <0.0,0.0,0.0>, <0.0,0.0,0.0>, <0.0,0.0,0.0>]);
    llSetPrimitiveParams([35, s]);
    return GP([35]);
}

string WSliceCyl(vector s)
{
    llSetPrimitiveParams([9, 1, 16, <0.4,0.4,0.4>, 0.5, <0.0,0.0,0.0>, <0.0,0.0,0.0>, <0.0,0.0,0.0>]);
    llSetPrimitiveParams([35, s]);
    return GP([35]);
}

string WSliceSphere(vector s)
{
    llSetPrimitiveParams([9, 3, 0, <0.5,0.5,0.5>, 0.0, <0.0,0.0,0.0>, <0.0,0.0,0.0>]);
    llSetPrimitiveParams([35, s]);
    return GP([35]);
}

string WSliceSculpt(vector s)
{
    llSetPrimitiveParams([9, 7, "50200000-0000-4000-8000-000000000001", 1]);
    llSetPrimitiveParams([35, s]);
    return GP([35]);
}

string WMaterial(integer m)
{
    llSetPrimitiveParams([2, m]);
    return GP([2]);
}

string WMaterialText(string m)
{
    llSetPrimitiveParams([2, m]);
    return GP([2]);
}

string WFlexi(integer on, integer softness, float gravity, float drag, float wind, float tension, vector force)
{
    llSetPrimitiveParams([9, 0, 0, <0.5,0.5,0.5>, 0.0, <0.0,0.0,0.0>, <0.0,0.0,0.0>, <0.0,0.0,0.0>]);
    llSetPrimitiveParams([21, on, softness, gravity, drag, wind, tension, force]);
    return GP([21]);
}

string WFlexiShort(integer on, integer softness, float gravity)
{
    llSetPrimitiveParams([9, 0, 0, <0.5,0.5,0.5>, 0.0, <0.0,0.0,0.0>, <0.0,0.0,0.0>, <0.0,0.0,0.0>]);
    llSetPrimitiveParams([21, on, softness, gravity]);
    return GP([21]);
}

string WLight(integer on, vector color, float intensity, float radius, float falloff)
{
    llSetPrimitiveParams([23, on, color, intensity, radius, falloff]);
    return GP([23]);
}

string WLightShort(integer on, vector color)
{
    llSetPrimitiveParams([23, on, color]);
    return GP([23]);
}

string WProjector(string texture, float fov, float focus, float ambiance)
{
    llSetPrimitiveParams([42, texture, fov, focus, ambiance]);
    return GP([42]);
}

string WProbe(integer on, float ambiance, float clip, integer flags)
{
    llSetPrimitiveParams([44, on, ambiance, clip, flags]);
    return GP([44]);
}

string WTypeSculptNil()
{
    llSetPrimitiveParams([9, 0, 0, <0.5,0.5,0.5>, 0.0, <0.0,0.0,0.0>, <0.0,0.0,0.0>, <0.0,0.0,0.0>]);
    llSetPrimitiveParams([9, 7, "PPNoSuchTexture", 1]);
    return GP([9]);
}

string Phantom()
{
    return (string)llGetStatus(16);
}

string FlexiPhantomCleared()
{
    llSetStatus(16, 0);
    return Phantom();
}

string FlexiPhantomOn()
{
    llSetStatus(16, 0);
    WFlexi(1, 0, 0.0, 0.0, 0.0, 0.0, <0.0,0.0,0.0>);
    return Phantom();
}

string FlexiPhantomOff()
{
    WFlexi(0, 0, 0.0, 0.0, 0.0, 0.0, <0.0,0.0,0.0>);
    return Phantom();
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
        llSay(0, "get_type_initial " + GP([9]));
        llSay(0, "type_box " + WR([9, 0, 0, <0.5,0.5,0.5>, 0.25, <0.1,0.2,0.0>, <0.3,0.0,0.0>, <0.0,0.1,0.0>], [9]));
        llSay(0, "type_cylinder " + WR([9, 1, 16, <0.4,0.4,0.4>, 0.5, <0.0,0.0,0.0>, <0.0,0.0,0.0>, <0.0,0.0,0.0>], [9]));
        llSay(0, "type_prism " + WR([9, 2, 48, <0.3,0.3,0.3>, 0.0, <0.0,0.0,0.0>, <1.0,0.0,0.0>, <0.0,0.0,0.0>], [9]));
        llSay(0, "type_sphere " + WR([9, 3, 0, <0.5,0.5,0.5>, 0.25, <0.0,0.0,0.0>, <0.0,0.0,0.0>], [9]));
        llSay(0, "type_torus " + WR([9, 4, 1, <0.2,0.2,0.2>, 0.0, <0.0,0.0,0.0>, <0.5,0.5,0.5>, <0.0,0.0,0.0>, <0.1,0.9,0.0>, <0.5,0.0,0.0>, 2.0, 0.5, 0.3], [9]));
        llSay(0, "type_tube " + WR([9, 5, 1, <0.2,0.2,0.2>, 0.0, <0.0,0.0,0.0>, <0.5,0.5,0.5>, <0.0,0.0,0.0>, <0.1,0.9,0.0>, <0.5,0.0,0.0>, 3.0, 0.25, 0.0], [9]));
        llSay(0, "type_ring " + WR([9, 6, 1, <0.2,0.2,0.2>, 0.0, <0.0,0.0,0.0>, <0.5,0.5,0.5>, <0.0,0.0,0.0>, <0.1,0.9,0.0>, <0.5,0.0,0.0>, 4.0, 0.75, 0.9], [9]));
        llSay(0, "type_clamp " + WR([9, 0, 99, <2.0,-1.0,0.5>, 5.0, <9.0,-9.0,0.0>, <9.0,-9.0,0.0>, <9.0,9.0,0.0>], [9]));
        llSay(0, "type_short_box " + WR([9, 0, 0, <0.5,0.5,0.5>], [9]));
        llSay(0, "type_sculpt_key " + WR([9, 7, "50200000-0000-4000-8000-000000000001", 1], [9]));
        llSay(0, "type_sculpt_type5 " + WR([9, 7, "50200000-0000-4000-8000-000000000001", 5], [9]));
        llSay(0, "type_sculpt_unknown_name " + WR([9, 7, "PPNoSuchTexture", 1], [9]));
        llSay(0, "slice_after_box " + WSliceBox(<0.2,0.8,0.0>));
        llSay(0, "slice_after_cylinder " + WSliceCyl(<0.3,0.9,0.0>));
        llSay(0, "slice_after_sphere " + WSliceSphere(<0.3,0.9,0.0>));
        llSay(0, "slice_after_sculpt " + WSliceSculpt(<0.1,0.5,0.0>));
        llSay(0, "slice_tight " + WSliceBox(<0.5,0.505,0.0>));
        llSay(0, "material_seven " + WMaterial(7));
        llSay(0, "material_text " + WMaterialText("3"));
        llSay(0, "material_refused " + WMaterial(8));
        llSay(0, "flexi_on " + WFlexi(1, 2, 1.234, 0.5678, 2.3456, 3.4567, <1.0,2.0,3.0>));
        llSay(0, "flexi_clamp " + WFlexi(1, 9, -50.0, 99.0, -99.0, 99.0, <0.0,0.0,0.0>));
        llSay(0, "flexi_short " + WFlexiShort(1, 2, 0.5));
        llSay(0, "flexi_off " + WFlexi(0, 0, 0.0, 0.0, 0.0, 0.0, <0.0,0.0,0.0>));
        llSay(0, "light_on " + WLight(1, <0.4,0.7,0.9>, 0.75, 5.0, 0.5));
        llSay(0, "light_clamp " + WLight(1, <2.0,-1.0,0.5>, 5.0, 0.001, 99.0));
        llSay(0, "light_short " + WLightShort(1, <1.0,1.0,1.0>));
        llSay(0, "light_off " + WLight(0, <0.0,0.0,0.0>, 0.0, 1.0, 0.1));
        llSay(0, "projector_off " + WProjector("", 1.0, 0.0, 0.5));
        llSay(0, "projector_on " + WProjector("50200000-0000-4000-8000-000000000002", 1.0, 0.0, 0.5));
        llSay(0, "projector_clamp " + WProjector("50200000-0000-4000-8000-000000000002", 99.0, -99.0, 99.0));
        llSay(0, "projector_name_missing " + WProjector("PPNoSuchTexture", 1.0, 0.0, 0.5));
        llSay(0, "projector_name_found " + WProjector("PPNamedTexture", 1.0, 0.0, 0.5));
        llSay(0, "probe_on " + WProbe(1, 50.123, 100.456, 3));
        llSay(0, "probe_clamp " + WProbe(1, 999.0, 9999.0, 300));
        llSay(0, "probe_off " + WProbe(0, 0.0, 0.0, 0));
        llSay(0, "type_sculpt_nil_after_box " + WTypeSculptNil());
        llSay(0, "flexi_phantom_cleared " + FlexiPhantomCleared());
        llSay(0, "flexi_phantom_on " + FlexiPhantomOn());
        llSay(0, "flexi_phantom_off " + FlexiPhantomOff());
        llSay(0, "flexi_curve_on " + WFlexi(1, 0, 0.0, 0.0, 0.0, 0.0, <0.0,0.0,0.0>));
        llSay(0, "final_text " + GP([26]));
        llSay(0, "final_all " + GP([7, 6, 33, 8, 29, 26, 27, 28]));
    }
}
