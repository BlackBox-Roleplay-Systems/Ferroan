string L(list l)
{
    return "[" + llDumpList2String(l, ",") + "]";
}

string K(key k)
{
    return "<" + (string)k + ">";
}

string T(string s)
{
    return "[" + s + "]";
}

default
{
    state_entry()
    {
        llSay(0, "desc_by_name " + T(osGetInventoryDesc("zeta")));
        llSay(0, "desc_by_key " + T(osGetInventoryDesc("00000000-0000-0000-0000-000000535005")));
        llSay(0, "desc_id_beats_name " + T(osGetInventoryDesc("00000000-0000-0000-0000-0000005350d1")));
        llSay(0, "desc_key_that_is_only_a_name " + T(osGetInventoryDesc("00000000-0000-0000-0000-0000005350c7")));
        llSay(0, "desc_uppercase_key " + T(osGetInventoryDesc("00000000-0000-0000-0000-0000005350D1")));
        llSay(0, "desc_compact_key " + T(osGetInventoryDesc("000000000000000000000000005350d1")));
        llSay(0, "desc_braced_key " + T(osGetInventoryDesc("{00000000-0000-0000-0000-0000005350d1}")));
        llSay(0, "desc_ordinal_case " + T(osGetInventoryDesc("alpha")));
        llSay(0, "desc_exact_case " + T(osGetInventoryDesc("Alpha")));
        llSay(0, "desc_empty_description " + T(osGetInventoryDesc("blank")));
        llSay(0, "desc_split_type " + T(osGetInventoryDesc("split")));
        llSay(0, "desc_missing_name " + T(osGetInventoryDesc("no-such-item")));
        llSay(0, "desc_empty_name " + T(osGetInventoryDesc("")));
        llSay(0, "owner_falls_back_to_owner " + K(osGetInventoryLastOwner("zeta")));
        llSay(0, "owner_last_owner_set " + K(osGetInventoryLastOwner("Alpha")));
        llSay(0, "owner_by_key " + K(osGetInventoryLastOwner("00000000-0000-0000-0000-000000535002")));
        llSay(0, "owner_id_beats_name " + K(osGetInventoryLastOwner("00000000-0000-0000-0000-0000005350d1")));
        llSay(0, "owner_ordinal_case " + K(osGetInventoryLastOwner("alpha")));
        llSay(0, "owner_missing_name " + K(osGetInventoryLastOwner("no-such-item")));
        llSay(0, "owner_both_nil " + K(osGetInventoryLastOwner("blank")));
        llSay(0, "item_key_full_perm " + K(osGetInventoryItemKey("zeta")));
        llSay(0, "item_key_not_full_perm " + K(osGetInventoryItemKey("Alpha")));
        llSay(0, "item_key_ordinal_case " + K(osGetInventoryItemKey("alpha")));
        llSay(0, "item_key_never_reads_id " + K(osGetInventoryItemKey("00000000-0000-0000-0000-000000535002")));
        llSay(0, "item_key_reads_the_name " + K(osGetInventoryItemKey("00000000-0000-0000-0000-0000005350d1")));
        llSay(0, "item_key_missing_name " + K(osGetInventoryItemKey("no-such-item")));
        llSay(0, "name_by_key " + T(osGetInventoryName(osGetInventoryItemKey("zeta"))));
        llSay(0, "name_of_the_item_named_as_a_key " + T(osGetInventoryName(osGetInventoryItemKey("00000000-0000-0000-0000-0000005350d1"))));
        llSay(0, "name_key_that_is_only_a_name " + T(osGetInventoryName((key)"00000000-0000-0000-0000-0000005350c7")));
        llSay(0, "name_zero_key " + T(osGetInventoryName((key)"00000000-0000-0000-0000-000000000000")));
        llSay(0, "name_unheld_key " + T(osGetInventoryName((key)"00000000-0000-0000-0000-0000005350ff")));
        llSay(0, "names_all_types " + L(osGetInventoryNames(-1)));
        llSay(0, "names_notecards " + L(osGetInventoryNames(7)));
        llSay(0, "names_textures " + L(osGetInventoryNames(0)));
        llSay(0, "names_objects " + L(osGetInventoryNames(6)));
        llSay(0, "names_scripts " + L(osGetInventoryNames(10)));
        llSay(0, "names_no_such_type " + L(osGetInventoryNames(99)));
        llSay(0, "keys_notecards " + L(osGetInventoryItemKeys(7)));
        llSay(0, "keys_textures_not_full_perm " + L(osGetInventoryItemKeys(0)));
        llSay(0, "keys_objects " + L(osGetInventoryItemKeys(6)));
        llSay(0, "keys_no_such_type " + L(osGetInventoryItemKeys(99)));
        llSay(0, "keys_all_types " + L(llDeleteSubList(osGetInventoryItemKeys(-1), llGetListLength(osGetInventoryItemKeys(-1)) - 1, llGetListLength(osGetInventoryItemKeys(-1)) - 1)));
        llSay(0, "keys_all_types_count " + (string)(llGetListLength(osGetInventoryItemKeys(-1))));
        llSay(0, "names_order_is_the_equality " + (string)(osGetInventoryNames(7) == ["zeta", "blank", "split"]));
        llSay(0, "keys_order_is_the_equality " + (string)(osGetInventoryItemKeys(7) == ["00000000-0000-0000-0000-0000005350d1", "00000000-0000-0000-0000-000000535003", "00000000-0000-0000-0000-000000535004"]));
    }
}
