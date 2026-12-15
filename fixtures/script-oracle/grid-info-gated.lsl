default
{
    state_entry()
    {
        llSay(0, "before");
        llSay(0, "name=[" + osGetGridName() + "]");
        llSay(0, "nick=[" + osGetGridNick() + "]");
        llSay(0, "home=[" + osGetGridHomeURI() + "]");
    }
}
