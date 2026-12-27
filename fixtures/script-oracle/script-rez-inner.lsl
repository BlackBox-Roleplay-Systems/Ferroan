//Phlox:lsl
// Q450e: the script of an object rezzed by a script.
default
{
    state_entry()
    {
        llSay(0, "inner start");
    }
    on_rez(integer p)
    {
        llSay(0, "inner onrez " + (string)p);
    }
}