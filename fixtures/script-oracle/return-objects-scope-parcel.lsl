default
{
    state_entry()
    {
        llSay(0, "scope_parcel=" + (string)(llReturnObjectsByOwner("00000000-0000-0000-0000-000000004561", 1)));
    }
}
