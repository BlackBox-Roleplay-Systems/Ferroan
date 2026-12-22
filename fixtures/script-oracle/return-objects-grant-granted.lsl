default
{
    state_entry()
    {
        llSay(0, "grant_granted_scope_three=" + (string)(llReturnObjectsByOwner("00000000-0000-0000-0000-000000004561", 3)));
        llSay(0, "grant_granted_scope_zero=" + (string)(llReturnObjectsByOwner("00000000-0000-0000-0000-000000004561", 0)));
        llSay(0, "grant_granted_by_id_bad_key=" + (string)(llReturnObjectsByID(["00000000-0000-0000-0000-000000004570", "not a key"])));
    }
}
