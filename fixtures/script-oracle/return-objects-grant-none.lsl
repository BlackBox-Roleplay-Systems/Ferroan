default
{
    state_entry()
    {
        llSay(0, "grant_none_bad_key=" + (string)(llReturnObjectsByOwner("not a key", 1)));
        llSay(0, "grant_none_null_key=" + (string)(llReturnObjectsByOwner(NULL_KEY, 1)));
        llSay(0, "grant_none_unknown_scope=" + (string)(llReturnObjectsByOwner("00000000-0000-0000-0000-000000004561", 3)));
        llSay(0, "grant_none_by_id=" + (string)(llReturnObjectsByID(["00000000-0000-0000-0000-000000004570"])));
    }
}
