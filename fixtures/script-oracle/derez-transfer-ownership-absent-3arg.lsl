default
{
    state_entry()
    {
        llSay(0, "absent_3arg=" + (string)(llTransferOwnership((key)"00000000-0000-0000-0000-000000004513", 2, [])));
    }
}
