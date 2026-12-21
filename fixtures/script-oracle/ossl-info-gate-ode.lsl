default
{
    state_entry()
    {
        llSay(0, "before");
        integer o = osCheckODE();
        llSay(0, "after [" + (string)o + "]");
    }
}
