string dump(list l)
{
    return "[" + llDumpList2String(l, "|") + "]";
}

default
{
    state_entry()
    {
        llSay(0, "onlink_set " + (string)iwAvatarOnLink(-1));
        llSay(0, "onlink_all_others " + (string)iwAvatarOnLink(-2));
        llSay(0, "onlink_all_children " + (string)iwAvatarOnLink(-3));
        llSay(0, "onlink_this " + (string)iwAvatarOnLink(-4));
        llSay(0, "onlink_root " + (string)iwAvatarOnLink(1));
        llSay(0, "onlink_zero " + (string)iwAvatarOnLink(0));
        llSay(0, "onlink_child " + (string)iwAvatarOnLink(2));
        llSay(0, "onlink_third " + (string)iwAvatarOnLink(3));
        llSay(0, "onlink_past " + (string)iwAvatarOnLink(99));
        llSay(0, "onlink_unknown_negative " + (string)iwAvatarOnLink(-99));
        llSay(0, "sitter_appearance_count " + (string)iwGetAppearanceParam("00000000-0000-0000-0000-000005620009", -1));
        llSay(0, "sitter_group_zero " + (string)iwActiveGroup("00000000-0000-0000-0000-000005620009", "00000000-0000-0000-0000-000000000000"));
        llSay(0, "sitter_plus " + (string)iwIsPlusUser("00000000-0000-0000-0000-000005620009"));
        llSay(0, "list_region " + dump(iwGetAgentList(4, ZERO_VECTOR, ZERO_VECTOR, [])));
    }
}
