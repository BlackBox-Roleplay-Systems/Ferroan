default
{
    state_entry()
    {
        llSay(0, "before");
        string n = osGetPhysicsEngineName();
        llSay(0, "after [" + n + "]");
    }
}
