default
{
    state_entry()
    {
        llSay(0, "present_badopt=" + (string)(llTransferOwnership((key)"00000000-0000-0000-0000-000000004512", 2, ["x"])));
        llSay(0, "present_badflag=" + (string)(llTransferOwnership((key)"00000000-0000-0000-0000-000000004512", 8, [])));
        llSay(0, "present_takecopy=" + (string)(llTransferOwnership((key)"00000000-0000-0000-0000-000000004512", 6, [])));
    }
}
