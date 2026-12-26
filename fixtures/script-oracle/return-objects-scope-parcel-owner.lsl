default
{
    state_entry()
    {
        llSay(0, "scope_parcel_owner=" + (string)(llReturnObjectsByOwner("00000000-0000-0000-0000-000000004561", 2)));
    }
}
