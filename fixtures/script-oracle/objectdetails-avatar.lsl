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
        llSay(0, "bbox_avatar " + LD(llGetBoundingBox((key)"00000000-0000-0000-0000-000000005555")));
        llSay(0, "details_name " + LD(llGetObjectDetails((key)"00000000-0000-0000-0000-000000005555", [OBJECT_NAME])));
        llSay(0, "details_desc " + LD(llGetObjectDetails((key)"00000000-0000-0000-0000-000000005555", [OBJECT_DESC])));
        llSay(0, "details_pos " + LD(llGetObjectDetails((key)"00000000-0000-0000-0000-000000005555", [OBJECT_POS])));
        llSay(0, "details_rot " + LD(llGetObjectDetails((key)"00000000-0000-0000-0000-000000005555", [OBJECT_ROT])));
        llSay(0, "details_velocity " + LD(llGetObjectDetails((key)"00000000-0000-0000-0000-000000005555", [OBJECT_VELOCITY])));
        llSay(0, "details_owner " + LD(llGetObjectDetails((key)"00000000-0000-0000-0000-000000005555", [OBJECT_OWNER])));
        llSay(0, "details_group " + LD(llGetObjectDetails((key)"00000000-0000-0000-0000-000000005555", [OBJECT_GROUP])));
        llSay(0, "details_creator " + LD(llGetObjectDetails((key)"00000000-0000-0000-0000-000000005555", [OBJECT_CREATOR])));
        llSay(0, "details_total_script_count " + LD(llGetObjectDetails((key)"00000000-0000-0000-0000-000000005555", [OBJECT_TOTAL_SCRIPT_COUNT])));
        llSay(0, "details_prim_equivalence " + LD(llGetObjectDetails((key)"00000000-0000-0000-0000-000000005555", [OBJECT_PRIM_EQUIVALENCE])));
        llSay(0, "details_server_cost " + LD(llGetObjectDetails((key)"00000000-0000-0000-0000-000000005555", [OBJECT_SERVER_COST])));
        llSay(0, "details_streaming_cost " + LD(llGetObjectDetails((key)"00000000-0000-0000-0000-000000005555", [OBJECT_STREAMING_COST])));
        llSay(0, "details_physics_cost " + LD(llGetObjectDetails((key)"00000000-0000-0000-0000-000000005555", [OBJECT_PHYSICS_COST])));
        llSay(0, "details_character_time " + LD(llGetObjectDetails((key)"00000000-0000-0000-0000-000000005555", [OBJECT_CHARACTER_TIME])));
        llSay(0, "details_root " + LD(llGetObjectDetails((key)"00000000-0000-0000-0000-000000005555", [OBJECT_ROOT])));
        llSay(0, "details_attached_point " + LD(llGetObjectDetails((key)"00000000-0000-0000-0000-000000005555", [OBJECT_ATTACHED_POINT])));
        llSay(0, "details_pathfinding_type " + LD(llGetObjectDetails((key)"00000000-0000-0000-0000-000000005555", [OBJECT_PATHFINDING_TYPE])));
        llSay(0, "details_physics " + LD(llGetObjectDetails((key)"00000000-0000-0000-0000-000000005555", [OBJECT_PHYSICS])));
        llSay(0, "details_phantom " + LD(llGetObjectDetails((key)"00000000-0000-0000-0000-000000005555", [OBJECT_PHANTOM])));
        llSay(0, "details_temp_on_rez " + LD(llGetObjectDetails((key)"00000000-0000-0000-0000-000000005555", [OBJECT_TEMP_ON_REZ])));
        llSay(0, "details_render_weight " + LD(llGetObjectDetails((key)"00000000-0000-0000-0000-000000005555", [OBJECT_RENDER_WEIGHT])));
        llSay(0, "details_hover_height " + LD(llGetObjectDetails((key)"00000000-0000-0000-0000-000000005555", [OBJECT_HOVER_HEIGHT])));
        llSay(0, "details_body_shape_type " + LD(llGetObjectDetails((key)"00000000-0000-0000-0000-000000005555", [OBJECT_BODY_SHAPE_TYPE])));
        llSay(0, "details_last_owner_id " + LD(llGetObjectDetails((key)"00000000-0000-0000-0000-000000005555", [OBJECT_LAST_OWNER_ID])));
        llSay(0, "details_click_action " + LD(llGetObjectDetails((key)"00000000-0000-0000-0000-000000005555", [OBJECT_CLICK_ACTION])));
        llSay(0, "details_unknown_code " + LD(llGetObjectDetails((key)"00000000-0000-0000-0000-000000005555", [9999])));
        llSay(0, "gcenter " + V(llGetGeometricCenter()));
    }
}
