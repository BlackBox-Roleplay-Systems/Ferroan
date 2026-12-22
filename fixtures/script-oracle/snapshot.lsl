integer gCount = 0;
float gRate = 0.0;
string gLabel = "";
vector gOffset = <0, 0, 0>;

default
{
    state_entry()
    {
        gCount = 42;
        gRate = 1.5;
        gLabel = "hi";
        gOffset = <1, 2, 3>;
        llListen(8, "", NULL_KEY, "");
        llSay(0, "entry");
    }
    changed(integer mask)
    {
    }
    touch_start(integer count)
    {
        llSay(0, "touch " + (string)count);
    }
}
