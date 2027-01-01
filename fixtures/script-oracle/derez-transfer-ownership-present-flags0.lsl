default
{
    state_entry()
    {
        llSay(0, "present_flags0=" + (string)(llTransferOwnership((key)"00000000-0000-0000-0000-000000004512", 0, [])));
    }
    changed(integer mask)
    {
        if (mask & 128)
            llSay(0, "present_owner_changed");
    }
}
