default
{
    state_entry()
    {
        llSay(0, "before");
        llSay(0, "home=[" + osGetGridHomeURI() + "]");
        llSay(0, "custom=[" + osGetGridCustom("ferroan-grid-key") + "]");
        llSay(0, "after");
    }
}
