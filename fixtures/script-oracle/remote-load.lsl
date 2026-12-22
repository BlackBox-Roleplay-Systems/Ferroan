// == match ==
//Phlox:lsl
default
{
    state_entry()
    {
        if (llGetScale() == <2.0, 0.5, 1.25>)
        {
            llSay(0, "copied");
        }
        else
        {
            llRemoteLoadScriptPin("00000000-0000-0000-0000-000004520001", "loader", 99, 1, 424242);
        }
    }
}
// == zeropin ==
//Phlox:lsl
default
{
    state_entry()
    {
        if (llGetScale() == <2.0, 0.5, 1.25>)
        {
            llSay(0, "copied");
        }
        else
        {
            llRemoteLoadScriptPin("00000000-0000-0000-0000-000004520001", "loader", 0, 1, 424242);
        }
    }
}
// == badkey ==
//Phlox:lsl
default
{
    state_entry()
    {
        if (llGetScale() == <2.0, 0.5, 1.25>)
        {
            llSay(0, "copied");
        }
        else
        {
            llRemoteLoadScriptPin("not a key", "loader", 99, 1, 424242);
        }
    }
}
// == missing ==
//Phlox:lsl
default
{
    state_entry()
    {
        if (llGetScale() == <2.0, 0.5, 1.25>)
        {
            llSay(0, "copied");
        }
        else
        {
            llRemoteLoadScriptPin("00000000-0000-0000-0000-000004520003", "loader", 99, 1, 424242);
        }
    }
}
// == missingcompact ==
//Phlox:lsl
default
{
    state_entry()
    {
        if (llGetScale() == <2.0, 0.5, 1.25>)
        {
            llSay(0, "copied");
        }
        else
        {
            llRemoteLoadScriptPin("00000000000000000000000004520003", "loader", 99, 1, 424242);
        }
    }
}
// == otherowner ==
//Phlox:lsl
default
{
    state_entry()
    {
        if (llGetScale() == <2.0, 0.5, 1.25>)
        {
            llSay(0, "copied");
        }
        else
        {
            llRemoteLoadScriptPin("00000000-0000-0000-0000-000004520001", "loader", 99, 1, 424242);
        }
    }
}
// == self ==
//Phlox:lsl
default
{
    state_entry()
    {
        if (llGetScale() == <2.0, 0.5, 1.25>)
        {
            llSay(0, "copied");
        }
        else
        {
            llRemoteLoadScriptPin("00000000-0000-0000-0000-000000001111", "loader", 99, 1, 424242);
        }
    }
}
// == noscript ==
//Phlox:lsl
default
{
    state_entry()
    {
        if (llGetScale() == <2.0, 0.5, 1.25>)
        {
            llSay(0, "copied");
        }
        else
        {
            llRemoteLoadScriptPin("00000000-0000-0000-0000-000004520001", "loader", 99, 1, 424242);
        }
    }
}
// == nomodify ==
//Phlox:lsl
default
{
    state_entry()
    {
        if (llGetScale() == <2.0, 0.5, 1.25>)
        {
            llSay(0, "copied");
        }
        else
        {
            llRemoteLoadScriptPin("00000000-0000-0000-0000-000004520001", "loader", 99, 1, 424242);
        }
    }
}
// == nopin ==
//Phlox:lsl
default
{
    state_entry()
    {
        if (llGetScale() == <2.0, 0.5, 1.25>)
        {
            llSay(0, "copied");
        }
        else
        {
            llRemoteLoadScriptPin("00000000-0000-0000-0000-000004520001", "loader", 99, 1, 424242);
        }
    }
}
// == mismatch ==
//Phlox:lsl
default
{
    state_entry()
    {
        if (llGetScale() == <2.0, 0.5, 1.25>)
        {
            llSay(0, "copied");
        }
        else
        {
            llRemoteLoadScriptPin("00000000-0000-0000-0000-000004520001", "loader", 99, 1, 424242);
        }
    }
}
// == stopped ==
//Phlox:lsl
default
{
    state_entry()
    {
        if (llGetScale() == <2.0, 0.5, 1.25>)
        {
            llSay(0, "copied");
        }
        else
        {
            llRemoteLoadScriptPin("00000000-0000-0000-0000-000004520001", "loader", 99, 0, 31337);
        }
    }
}
// == deprecated ==
//Phlox:lsl
default
{
    state_entry()
    {
        if (llGetScale() == <2.0, 0.5, 1.25>)
        {
            llSay(0, "copied");
        }
        else
        {
            llRemoteLoadScript("00000000-0000-0000-0000-000004520001", "loader", 1, 424242);
        }
    }
}
// == setpin ==
//Phlox:lsl
default
{
    state_entry()
    {
        if (llGetScale() == <2.0, 0.5, 1.25>)
        {
            llSay(0, "copied");
        }
        else
        {
            llRemoteLoadScriptPin("00000000-0000-0000-0000-000004520001", "loader", 4242, 1, 424242);
        }
    }
}
// == setpin-set ==
default
{
    state_entry()
    {
        llSetRemoteScriptAccessPin(4242);
    }
}
