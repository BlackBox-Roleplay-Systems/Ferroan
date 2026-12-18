integer gi;
string gs;

default
{
    state_entry()
    {
        gi = 42;
        gs = "hello";
        llSay(0, "entry");
    }
}
