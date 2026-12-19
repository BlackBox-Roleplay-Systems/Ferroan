default
{
    state_entry()
    {
        llSay(0, "mix_self_by_id=" + (string)(llReturnObjectsByID(["00000000-0000-0000-0000-000000004580"])));
    }
}
