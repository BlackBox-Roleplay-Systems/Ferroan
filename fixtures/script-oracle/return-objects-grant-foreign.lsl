default
{
    state_entry()
    {
        llSay(0, "grant_foreign_by_owner=" + (string)(llReturnObjectsByOwner("00000000-0000-0000-0000-000000004561", 1)));
        llSay(0, "grant_foreign_by_id=" + (string)(llReturnObjectsByID(["00000000-0000-0000-0000-000000004570"])));
    }
}
