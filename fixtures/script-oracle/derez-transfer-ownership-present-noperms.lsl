default
{
    state_entry()
    {
        llSay(0, "present_noperms=" + (string)(llTransferOwnership((key)"00000000-0000-0000-0000-000000004512", 2, [])));
    }
}
