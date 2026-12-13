default
{
    state_entry()
    {
        llSay(0, "before");
        string t = osGetPhysicsEngineType();
        llSay(0, "after [" + t + "]");
    }
}
