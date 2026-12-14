default
{
    state_entry()
    {
        llSay(0, "before");
        osGetInertiaData();
        llSay(0, "after");
    }
}
