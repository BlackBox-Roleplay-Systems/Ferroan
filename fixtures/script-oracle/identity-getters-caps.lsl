default
{
    state_entry()
    {
        llSetObjectName("nnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnn");
        llSay(0, "name_ascii " + llGetObjectName());
        llSetObjectName("éééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééé");
        llSay(0, "name_wide " + llGetObjectName());
        llSetObjectName("nnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnn");
        llSay(0, "name_exact " + llGetObjectName());
        llSetObjectDesc("dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd");
        llSay(0, "desc_ascii " + llGetObjectDesc());
        llSetObjectDesc("ddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddéx");
        llSay(0, "desc_split " + llGetObjectDesc());
        llSetObjectDesc("");
        llSay(0, "desc_empty " + llGetObjectDesc());
        llSetObjectName("Renamed");
        llSay(0, "name_short " + llGetObjectName());
        llSetObjectName("");
        llSay(0, "name_empty " + llGetObjectName());
    }
}
