// Q371's id-text section: the receiver says what its handler got and
// whether the delivered id is the zero key.
default
{
    state_entry()
    {
        llSay(101, "recv entry");
    }
    link_message(integer sender_num, integer num, string str, key id)
    {
        string eq = "0";
        if (id == NULL_KEY)
        {
            eq = "1";
        }
        llSay(101, "recv got " + (string)sender_num + " " + (string)num + " " + str + " " + (string)id + " eq=" + eq);
    }
}
