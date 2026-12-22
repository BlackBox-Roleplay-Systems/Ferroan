default
{
    state_entry()
    {
        llSay(0, "name=[" + osGetGridName() + "]");
        llSay(0, "nick=[" + osGetGridNick() + "]");
        llSay(0, "home=[" + osGetGridHomeURI() + "]");
        llSay(0, "gatekeeper=[" + osGetGridGatekeeperURI() + "]");
        llSay(0, "login=[" + osGetGridLoginURI() + "]");
        llSay(0, "custom=[" + osGetGridCustom("ferroan-grid-key") + "]");
        llSay(0, "absent=[" + osGetGridCustom("absent-key") + "]");
        llSay(0, "empty=[" + osGetGridCustom("") + "]");
        llSay(0, "done");
    }
}
