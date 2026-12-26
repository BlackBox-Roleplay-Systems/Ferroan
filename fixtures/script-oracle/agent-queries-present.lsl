string dump(list l)
{
    return "[" + llDumpList2String(l, "|") + "]";
}

default
{
    state_entry()
    {
        llSay(0, "plus_present " + (string)iwIsPlusUser("00000000-0000-0000-0000-000005620001"));
        llSay(0, "plus_absent " + (string)iwIsPlusUser("00000000-0000-0000-0000-000005620002"));
        llSay(0, "plus_zero " + (string)iwIsPlusUser("00000000-0000-0000-0000-000000000000"));
        llSay(0, "plus_malformed " + (string)iwIsPlusUser("not a key"));
        llSay(0, "group_resident_a " + (string)iwActiveGroup("00000000-0000-0000-0000-000005620001", "00000000-0000-0000-0000-000005620004"));
        llSay(0, "group_resident_b " + (string)iwActiveGroup("00000000-0000-0000-0000-000005620001", "00000000-0000-0000-0000-000005620005"));
        llSay(0, "group_resident_zero " + (string)iwActiveGroup("00000000-0000-0000-0000-000005620001", "00000000-0000-0000-0000-000000000000"));
        llSay(0, "group_absent_a " + (string)iwActiveGroup("00000000-0000-0000-0000-000005620002", "00000000-0000-0000-0000-000005620004"));
        llSay(0, "group_malformed_target " + (string)iwActiveGroup("not a key", "00000000-0000-0000-0000-000005620004"));
        llSay(0, "group_malformed_group " + (string)iwActiveGroup("00000000-0000-0000-0000-000005620001", "not a key"));
        llSay(0, "group_prim_zero " + (string)iwActiveGroup("00000000-0000-0000-0000-000005620006", "00000000-0000-0000-0000-000000000000"));
        llSay(0, "group_prim_a " + (string)iwActiveGroup("00000000-0000-0000-0000-000005620006", "00000000-0000-0000-0000-000005620004"));
        llSay(0, "onlink_root_empty " + (string)iwAvatarOnLink(1));
        llSay(0, "onlink_zero_empty " + (string)iwAvatarOnLink(0));
        llSay(0, "onlink_past_empty " + (string)iwAvatarOnLink(3));
        llSay(0, "appearance_count " + (string)iwGetAppearanceParam("00000000-0000-0000-0000-000005620001", -1));
        llSay(0, "appearance_first " + (string)iwGetAppearanceParam("00000000-0000-0000-0000-000005620001", 0));
        llSay(0, "appearance_last " + (string)iwGetAppearanceParam("00000000-0000-0000-0000-000005620001", 4));
        llSay(0, "appearance_past_end " + (string)iwGetAppearanceParam("00000000-0000-0000-0000-000005620001", 5));
        llSay(0, "appearance_below " + (string)iwGetAppearanceParam("00000000-0000-0000-0000-000005620001", -2));
        llSay(0, "appearance_absent " + (string)iwGetAppearanceParam("00000000-0000-0000-0000-000005620002", -1));
        llSay(0, "appearance_malformed " + (string)iwGetAppearanceParam("not a key", -1));
        llSay(0, "list_region " + dump(iwGetAgentList(4, ZERO_VECTOR, ZERO_VECTOR, [])));
        llSay(0, "list_region_details " + dump(iwGetAgentList(4, ZERO_VECTOR, ZERO_VECTOR, [OBJECT_NAME, OBJECT_OWNER])));
        llSay(0, "list_region_unparsable_param " + dump(iwGetAgentList(4, ZERO_VECTOR, ZERO_VECTOR, ["no", OBJECT_NAME])));
        llSay(0, "list_region_all_unparsable_params " + dump(iwGetAgentList(4, ZERO_VECTOR, ZERO_VECTOR, ["no", "not a key"])));
        llSay(0, "list_region_excludenpc " + dump(iwGetAgentList(67108868, ZERO_VECTOR, ZERO_VECTOR, [])));
        llSay(0, "list_invalid_scope_zero " + dump(iwGetAgentList(0, ZERO_VECTOR, ZERO_VECTOR, [])));
        llSay(0, "list_invalid_scope_three " + dump(iwGetAgentList(3, ZERO_VECTOR, ZERO_VECTOR, [])));
    }
}
