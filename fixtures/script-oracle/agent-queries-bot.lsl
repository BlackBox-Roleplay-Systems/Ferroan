string dump(list l)
{
    return "[" + llDumpList2String(l, "|") + "]";
}

default
{
    state_entry()
    {
        llSay(0, "bot_plus " + (string)iwIsPlusUser("00000000-0000-0000-0000-000005620003"));
        llSay(0, "bot_group_a " + (string)iwActiveGroup("00000000-0000-0000-0000-000005620003", "00000000-0000-0000-0000-000005620004"));
        llSay(0, "bot_group_zero " + (string)iwActiveGroup("00000000-0000-0000-0000-000005620003", "00000000-0000-0000-0000-000000000000"));
        llSay(0, "bot_onlink_root " + (string)iwAvatarOnLink(1));
        llSay(0, "bot_appearance_count " + (string)iwGetAppearanceParam("00000000-0000-0000-0000-000005620003", -1));
        llSay(0, "bot_appearance_first " + (string)iwGetAppearanceParam("00000000-0000-0000-0000-000005620003", 0));
        llSay(0, "bot_appearance_past " + (string)iwGetAppearanceParam("00000000-0000-0000-0000-000005620003", 999));
        llSay(0, "bot_appearance_absent " + (string)iwGetAppearanceParam("00000000-0000-0000-0000-000005620002", -1));
        llSay(0, "list_region " + dump(iwGetAgentList(4, ZERO_VECTOR, ZERO_VECTOR, [])));
        llSay(0, "list_region_excludenpc " + dump(iwGetAgentList(67108868, ZERO_VECTOR, ZERO_VECTOR, [])));
        llSay(0, "list_region_details " + dump(iwGetAgentList(4, ZERO_VECTOR, ZERO_VECTOR, [OBJECT_NAME, OBJECT_OWNER])));
        llSay(0, "list_box_resident " + dump(iwGetAgentList(4, <60.0, 60.0, 0.0>, <70.0, 70.0, 0.0>, [])));
        llSay(0, "list_box_bot " + dump(iwGetAgentList(4, <95.0, 95.0, 0.0>, <105.0, 105.0, 0.0>, [])));
    }
}
