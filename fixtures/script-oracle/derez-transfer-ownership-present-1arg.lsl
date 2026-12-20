default
{
    state_entry()
    {
        llSay(0, "present_1arg=" + (string)(llTransferOwnership("00000000-0000-0000-0000-000000004512")));
    }
}
