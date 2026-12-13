default
{
    state_entry()
    {
        llSay(0, "type [" + osGetPhysicsEngineType() + "]");
        llSay(0, "name [" + osGetPhysicsEngineName() + "]");
        llSay(0, "ode [" + (string)osCheckODE() + "]");
    }
}
