default
{
    state_entry()
    {
        llSay(101, "first entry");
    }
    link_message(integer sender_num, integer num, string str, key id)
    {
        llSay(101, "first got " + (string)sender_num + " " + (string)num + " " + str + " " + (string)id);
    }
}
