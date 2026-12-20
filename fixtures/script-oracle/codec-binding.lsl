default
{
    state_entry()
    {
        llSay(0, "b16-encode " + (string)(iwStringCodec("Hello, World!", "base16", 1, [])));
        llSay(0, "b64-decode " + (string)(iwStringCodec("SABlAGwAbABvACwAIABXAG8AcgBsAGQAIQA=", "base64", 0, [])));
        llSay(0, "uuid-validate-pass " + (string)(iwStringCodec("0F8B4C9A-1234-5678-9ABC-DEF012345678", "uuid", 2, [])));
        llSay(0, "b4k-validate-invalid " + (string)(iwStringCodec("Hello", "base4k", 2, [])));
        llSay(0, "inp-codec-string " + (string)(iwStringCodec("48656c6c6f", "base64", 1, ["input codec", "base16"])));
        llSay(0, "param-string " + (string)(iwStringCodec("x", "base16", 1, ["input codec", "rot13"])));
        llSay(0, "param-int " + (string)(iwStringCodec("x", "base16", 1, ["input codec", 7])));
        llSay(0, "param-float " + (string)(iwStringCodec("x", "base16", 1, ["input codec", 1.5])));
        llSay(0, "param-key " + (string)(iwStringCodec("x", "base16", 1, ["input codec", (key)"0F8B4C9A-1234-5678-9ABC-DEF012345678"])));
        llSay(0, "param-vector " + (string)(iwStringCodec("x", "base16", 1, ["input codec", <1.5, 2, -3>])));
        llSay(0, "param-rotation " + (string)(iwStringCodec("x", "base16", 1, ["input codec", <0, 0, 0, 1>])));
        llSay(0, "unknown-codec " + (string)(iwStringCodec("x", "rot13", 1, [])));
        llSay(0, "empty-codec " + (string)(iwStringCodec("x", "", 0, [])));
        llSay(0, "two-pair-last-wins " + (string)(iwStringCodec("48656c6c6f", "base64", 1, ["input codec", "base16", "input codec", "rot13"])));
        iwStringCodec("0z", "base16", 0, []);
    }
}
