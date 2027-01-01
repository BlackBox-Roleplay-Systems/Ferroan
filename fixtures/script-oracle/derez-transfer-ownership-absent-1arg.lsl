default
{
    state_entry()
    {
        llSay(0, "absent_1arg=" + (string)(llTransferOwnership("00000000-0000-0000-0000-000000004513")));
    }
}
