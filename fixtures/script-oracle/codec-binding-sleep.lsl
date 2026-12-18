default
{
    state_entry()
    {
        integer i;
        string s;
        for (i = 0; i < 100; i++) s += "0123456789";
        iwStringCodec(s, "base16", 1, []);
    }
}
