// P4.G4.1's quota writer: a solo prim whose script fills the byte
// account past its cap with eight 16384-byte values — the seed
// doubled ten times — then proves the account's figures.
default
{
    state_entry()
    {
        llSay(0, "quota entry");
        string v = "0123456789abcdef";
        integer i;
        for (i = 0; i < 10; i = i + 1) v = v + v;
        integer r;
        r = llLinksetDataWrite("q0", v);
        llSay(0, "quota w0 " + (string)r);
        llSay(0, "quota a0 " + (string)llLinksetDataAvailable());
        r = llLinksetDataWrite("q1", v);
        llSay(0, "quota w1 " + (string)r);
        llSay(0, "quota a1 " + (string)llLinksetDataAvailable());
        r = llLinksetDataWrite("q2", v);
        llSay(0, "quota w2 " + (string)r);
        llSay(0, "quota a2 " + (string)llLinksetDataAvailable());
        r = llLinksetDataWrite("q3", v);
        llSay(0, "quota w3 " + (string)r);
        llSay(0, "quota a3 " + (string)llLinksetDataAvailable());
        r = llLinksetDataWrite("q4", v);
        llSay(0, "quota w4 " + (string)r);
        llSay(0, "quota a4 " + (string)llLinksetDataAvailable());
        r = llLinksetDataWrite("q5", v);
        llSay(0, "quota w5 " + (string)r);
        llSay(0, "quota a5 " + (string)llLinksetDataAvailable());
        r = llLinksetDataWrite("q6", v);
        llSay(0, "quota w6 " + (string)r);
        llSay(0, "quota a6 " + (string)llLinksetDataAvailable());
        r = llLinksetDataWrite("q7", v);
        llSay(0, "quota w7 " + (string)r);
        llSay(0, "quota a7 " + (string)llLinksetDataAvailable());
        r = llLinksetDataWrite("q8", v);
        llSay(0, "quota w8 " + (string)r);
        r = llLinksetDataWrite("q0", "small");
        llSay(0, "quota s0 " + (string)r);
        r = llLinksetDataWrite("q3", "");
        llSay(0, "quota d3 " + (string)r);
        llSay(0, "quota c " + (string)llLinksetDataCountKeys());
        llSay(0, "quota f " + (string)llLinksetDataAvailable());
        llSay(0, "quota done");
    }
    linkset_data(integer action, string name, string value)
    {
        if (value == "")
            llSay(0, "quota got " + (string)action + " " + name + " ");
        else
            llSay(0, "quota got " + (string)action + " " + name + " " + llGetSubString(value, 0, 15));
    }
}
