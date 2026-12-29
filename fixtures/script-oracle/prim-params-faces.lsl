string F(float f)
{
    if (f != f) return "nan";
    string s = "+";
    if (f < 0.0)
    {
        s = "-";
        f = -f;
    }
    else if (f == 0.0)
    {
        if (llAtan2(0.0, f) > 1.0) s = "-";
        return s + "0";
    }
    if (f - f != 0.0) return s + "inf";
    integer e = 0;
    while (f >= 2.0)
    {
        f = f / 2.0;
        e = e + 1;
    }
    while (f < 1.0)
    {
        f = f * 2.0;
        e = e - 1;
    }
    return s + (string)((integer)(f * 8388608.0)) + "p" + (string)(e - 23);
}

string V(vector v)
{
    return "<" + F(v.x) + "," + F(v.y) + "," + F(v.z) + ">";
}

string Q(rotation q)
{
    return "<" + F(q.x) + "," + F(q.y) + "," + F(q.z) + "," + F(q.s) + ">";
}

string R(list l)
{
    integer n = llGetListLength(l);
    string s = (string)n;
    integer i = 0;
    integer t = 0;
    while (i < n)
    {
        t = llGetListEntryType(l, i);
        s = s + "|" + (string)t + ":";
        if (t == 1) s = s + (string)llList2Integer(l, i);
        else if (t == 2) s = s + F(llList2Float(l, i));
        else if (t == 5) s = s + V(llList2Vector(l, i));
        else if (t == 6) s = s + Q(llList2Rot(l, i));
        else s = s + llList2String(l, i);
        i = i + 1;
    }
    return s;
}

string PFG(list r)
{
    return R(llGetPrimitiveParams(r));
}

string PfPair(integer code)
{
    return PFG([code, 0]) + " / " + PFG([code, 4]);
}

string PfLK(integer link, list r)
{
    return R(llGetLinkPrimitiveParams(link, r));
}

string PfC(integer face, vector c, float a)
{
    llSetPrimitiveParams([18, face, c, a]);
    return PfPair(18);
}

string PfT(string tex, integer face, vector rep, vector off, float rot)
{
    llSetPrimitiveParams([17, face, tex, rep, off, rot]);
    return PfPair(17);
}

string PfGlow(integer face, float g)
{
    llSetPrimitiveParams([25, face, g]);
    return PfPair(25);
}

string PfFb(integer face, integer bright)
{
    llSetPrimitiveParams([20, face, bright]);
    return PfPair(20);
}

string PfBs(integer face, integer shiny, integer bump)
{
    llSetPrimitiveParams([19, face, shiny, bump]);
    return PfPair(19);
}

string PfTg(integer face, integer mode)
{
    llSetPrimitiveParams([22, face, mode]);
    return PfPair(22);
}

string PfIw(integer face, float a)
{
    llSetPrimitiveParams([11001, face, a]);
    return PFG([11001, 0]);
}

string PfNm(integer face, string tex, vector rep, vector off, float rot)
{
    llSetPrimitiveParams([37, face, tex, rep, off, rot]);
    return PfPair(37);
}

string PfSp(integer face, string tex, vector rep, vector off, float rot, vector col, integer gloss, integer env)
{
    llSetPrimitiveParams([36, face, tex, rep, off, rot, col, gloss, env]);
    return PfPair(36);
}

string PfAm(integer face, integer mode, integer cutoff)
{
    llSetPrimitiveParams([38, face, mode, cutoff]);
    return PfPair(38);
}

string PfRm(integer face, string mat)
{
    llSetPrimitiveParams([49, face, mat]);
    return PfPair(49);
}

string PfGb(integer face, string tex, vector rep, vector off, float rot, vector col, float alpha, integer mode, float cutoff, integer dbl)
{
    llSetPrimitiveParams([48, face, tex, rep, off, rot, col, alpha, mode, cutoff, dbl]);
    return PfPair(48);
}

string PfGn(integer face, string tex, vector rep, vector off, float rot)
{
    llSetPrimitiveParams([45, face, tex, rep, off, rot]);
    return PfPair(45);
}

string PfGm(integer face, string tex, vector rep, vector off, float rot, float metal, float rough)
{
    llSetPrimitiveParams([47, face, tex, rep, off, rot, metal, rough]);
    return PfPair(47);
}

string PfGe(integer face, string tex, vector rep, vector off, float rot, vector tint)
{
    llSetPrimitiveParams([46, face, tex, rep, off, rot, tint]);
    return PfPair(46);
}

string PfCAlphaStr()
{
    llSetPrimitiveParams([18, 0, <1.0,0.0,0.0>, "0.5"]);
    return PfPair(18);
}

string PfCAlphaBad()
{
    llSetPrimitiveParams([18, 0, <1.0,0.0,0.0>, "abc"]);
    return PfPair(18);
}

string PfCColorBad()
{
    llSetPrimitiveParams([18, 0, 5, 0.5]);
    return PfPair(18);
}

string PfNmBad()
{
    llSetPrimitiveParams([37, 0, "ppftex", 5, <0.0,0.0,0.0>, 0.0]);
    return PfPair(37);
}

string StopColorMissing()
{
    llSetPrimitiveParams([18, 0, <1.0,0.0,0.0>]);
    return PfPair(18);
}

string StopColorFaceNotInt()
{
    llSetPrimitiveParams([18, <1.0,0.0,0.0>, <1.0,0.0,0.0>, 0.5, 25, 0, 0.5]);
    return PfPair(18) + " / " + PFG([25, 0]);
}

string StopColorAlphaBad()
{
    llSetPrimitiveParams([18, 0, <1.0,0.0,0.0>, "abc", 25, 0, 0.5]);
    return PfPair(18) + " / " + PFG([25, 0]);
}

string StopTextureMissing()
{
    llSetPrimitiveParams([17, 0, "ppftex", <1.0,1.0,0.0>, <0.0,0.0,0.0>, 0.0]);
    llSetPrimitiveParams([17, 0, "ppftex", <2.0,2.0,0.0>, <0.0,0.0,0.0>]);
    return PfPair(17);
}

string StopGltfNotFound()
{
    llSetPrimitiveParams([48, 0, "nothere", <1.0,1.0,0.0>, <0.0,0.0,0.0>, 0.0, <1.0,1.0,1.0>, 1.0, 0, 0.0, 0, 25, 0, 0.5]);
    return PfPair(48) + " / " + PFG([25, 0]);
}

string StopRenderMaterialNotFound()
{
    llSetPrimitiveParams([49, 0, "nothere", 25, 0, 0.5]);
    return PfPair(49) + " / " + PFG([25, 0]);
}

string StopAlphaModePast()
{
    llSetPrimitiveParams([38, 0, 4, 0, 25, 0, 0.5]);
    return PfPair(38) + " / " + PFG([25, 0]);
}

string StopNormalWrongType()
{
    llSetPrimitiveParams([37, 0, "ppftex", 5, <0.0,0.0,0.0>, 0.0, 25, 0, 0.5]);
    return PfPair(37) + " / " + PFG([25, 0]);
}

string StopFacePast()
{
    llSetPrimitiveParams([18, 6, <1.0,0.0,0.0>, 1.0]);
    llSetPrimitiveParams([17, 6, "ppftex", <1.0,1.0,0.0>, <0.0,0.0,0.0>, 0.0]);
    llSetPrimitiveParams([25, 6, 1.0]);
    llSetPrimitiveParams([20, 6, 1]);
    llSetPrimitiveParams([19, 6, 3, 31]);
    llSetPrimitiveParams([22, 6, 1]);
    llSetPrimitiveParams([11001, 6, 0.5]);
    llSetPrimitiveParams([37, 6, "ppftex", <1.0,1.0,0.0>, <0.0,0.0,0.0>, 0.0]);
    llSetPrimitiveParams([36, 6, "ppftex", <1.0,1.0,0.0>, <0.0,0.0,0.0>, 0.0, <1.0,1.0,1.0>, 1, 0]);
    llSetPrimitiveParams([38, 6, 1, 0]);
    llSetPrimitiveParams([49, 6, "00000000-0000-0000-0000-0000503000a3"]);
    llSetPrimitiveParams([48, 6, "ppftex", <1.0,1.0,0.0>, <0.0,0.0,0.0>, 0.0, <1.0,1.0,1.0>, 1.0, 0, 0.0, 0]);
    return PfPair(18) + " / " + PFG([25, 0]) + " / " + PFG([11001, 0]) + " / " + PfPair(49);
}

string StopGltfNegativeFace()
{
    llSetPrimitiveParams([48, -2, "ppftex", <1.0,1.0,0.0>, <0.0,0.0,0.0>, 0.0, <1.0,1.0,1.0>, 1.0, 0, 0.0, 0]);
    return PfPair(48);
}

string SetKeyFace0()
{
    llSetPrimitiveParams([17, 0, "ppftex", <1.0,1.0,0.0>, <0.0,0.0,0.0>, 0.0]);
    return "ok";
}

string SetKeyFace1()
{
    llSetPrimitiveParams([17, 1, "00000000-0000-0000-0000-0000503000a2", <1.0,1.0,0.0>, <0.0,0.0,0.0>, 0.0]);
    return "ok";
}

string SetKeyRenderMaterial()
{
    llSetPrimitiveParams([49, 0, "00000000-0000-0000-0000-0000503000a3"]);
    return "ok";
}

string SetKeyGltf()
{
    llSetPrimitiveParams([48, 0, "00000000-0000-0000-0000-0000503000a2", <1.0,1.0,0.0>, <0.0,0.0,0.0>, 0.0, <1.0,1.0,1.0>, 1.0, 0, 0.0, 0]);
    return "ok";
}

string SetKeyGltfNamed()
{
    llSetPrimitiveParams([45, 0, "ppftex", <1.0,1.0,0.0>, <0.0,0.0,0.0>, 0.0]);
    return "ok";
}

string SetKeyGltfRender()
{
    llSetPrimitiveParams([49, 4, "00000000-0000-0000-0000-0000503000a4"]);
    return "ok";
}

string PfLinkChildTexByName()
{
    llSetLinkPrimitiveParams(2, [17, 0, "ppftex", <1.0,1.0,0.0>, <0.0,0.0,0.0>, 0.0]);
    return PfLK(2, [17, 0]);
}

string PfLinkChildTexByKey()
{
    llSetLinkPrimitiveParams(2, [17, 4, "00000000-0000-0000-0000-0000503000a2", <1.0,1.0,0.0>, <0.0,0.0,0.0>, 0.0]);
    return PfLK(2, [17, 4]);
}

string PfLinkChildAllSidesColour()
{
    llSetLinkPrimitiveParams(2, [18, ALL_SIDES, <1.0,0.0,0.0>, 1.0]);
    return PfLK(2, [18, 0]) + " " + PfLK(2, [18, 4]);
}

string PfLinkSetColour()
{
    llSetLinkPrimitiveParams(-1, [18, 0, <0.0,1.0,0.0>, 1.0]);
    return "root " + PfLK(1, [18, 0]) + " child " + PfLK(2, [18, 0]);
}

string PfLinkChildrenColour()
{
    llSetLinkPrimitiveParams(-3, [18, 0, <0.0,0.0,1.0>, 1.0]);
    return "root " + PfLK(1, [18, 0]) + " child " + PfLK(2, [18, 0]);
}

string PfLinkThisColour()
{
    llSetLinkPrimitiveParams(-4, [18, 0, <1.0,1.0,0.0>, 1.0]);
    return PfLK(-4, [18, 0]);
}

string PfLinkTargetMid()
{
    llSetLinkPrimitiveParams(-1, [18, 0, <0.0,0.0,0.0>, 1.0, 34, 2, 18, 0, <1.0,0.5,0.25>, 1.0]);
    return "root " + PfLK(1, [18, 0]) + " child " + PfLK(2, [18, 0]);
}

string PfLinkPast()
{
    llSetLinkPrimitiveParams(99, [18, 0, <1.0,1.0,1.0>, 1.0]);
    return "root " + PfLK(1, [18, 0]) + " child " + PfLK(2, [18, 0]);
}

string PfLinkChildGltfBase()
{
    llSetLinkPrimitiveParams(2, [48, 0, "00000000-0000-0000-0000-0000503000a3", <1.0,1.0,0.0>, <0.0,0.0,0.0>, 0.0, <0.25,0.5,0.75>, 1.0, 1, 0.0, 0]);
    return PfLK(2, [48, 0]);
}

string PfLinkChildRenderMaterial()
{
    llSetLinkPrimitiveParams(2, [49, ALL_SIDES, "00000000-0000-0000-0000-0000503000a4"]);
    return "child " + PfLK(2, [49, 0]) + " root " + PfLK(1, [49, 0]);
}

default
{
    state_entry()
    {
        llSay(0, "color_initial " + PFG([18, ALL_SIDES]));
        llSay(0, "texture_initial " + PFG([17, 0]) + " / " + PFG([17, 4]));
        llSay(0, "glow_initial " + PFG([25, ALL_SIDES]));
        llSay(0, "fullbright_initial " + PFG([20, ALL_SIDES]));
        llSay(0, "bumpshiny_initial " + PFG([19, ALL_SIDES]));
        llSay(0, "texgen_initial " + PFG([22, ALL_SIDES]));
        llSay(0, "iwalpha_initial " + PFG([11001, 0]));
        llSay(0, "normal_initial " + PFG([37, 0]) + " / " + PFG([37, 4]));
        llSay(0, "specular_initial " + PFG([36, 0]) + " / " + PFG([36, 4]));
        llSay(0, "alphamode_initial " + PFG([38, ALL_SIDES]));
        llSay(0, "rendermaterial_initial " + PFG([49, ALL_SIDES]));
        llSay(0, "gltfb_base_initial " + PFG([48, 0]) + " / " + PFG([48, 4]));
        llSay(0, "gltf_normal_initial " + PFG([45, 0]) + " / " + PFG([45, 4]));
        llSay(0, "gltf_metal_initial " + PFG([47, 0]) + " / " + PFG([47, 4]));
        llSay(0, "gltf_emissive_initial " + PFG([46, 0]) + " / " + PFG([46, 4]));
        llSay(0, "color_allsides " + PfC(ALL_SIDES, <0.25,0.5,0.75>, 0.5));
        llSay(0, "color_face0 " + PfC(0, <1.0,0.0,0.0>, 1.0));
        llSay(0, "color_face4 " + PfC(4, <0.0,1.0,0.0>, 0.25));
        llSay(0, "color_clamp " + PfC(ALL_SIDES, <2.0,-1.0,0.5>, 1.5));
        llSay(0, "color_alpha_string " + PfCAlphaStr());
        llSay(0, "color_alpha_bad " + PfCAlphaBad());
        llSay(0, "color_bad " + PfCColorBad());
        llSay(0, "texture_allsides_byname " + PfT("ppftex", ALL_SIDES, <2.0,3.0,0.0>, <0.5,0.25,0.0>, 0.0));
        llSay(0, "texture_face0_bykey " + PfT("00000000-0000-0000-0000-0000503000a1", 0, <1.0,1.0,0.0>, <0.0,0.0,0.0>, 1.5707964));
        llSay(0, "texture_allsides_missing " + PfT("nothere", ALL_SIDES, <4.0,4.0,0.0>, <0.0,0.0,0.0>, 0.0));
        llSay(0, "texture_allsides_empty " + PfT("", ALL_SIDES, <5.0,5.0,0.0>, <0.0,0.0,0.0>, 0.0));
        llSay(0, "texture_store_round " + PfT("ppftex", ALL_SIDES, <1000.0,0.0001,0.0>, <2.5,-3.5,0.0>, 7.853982));
        llSay(0, "glow_allsides " + PfGlow(ALL_SIDES, 0.5));
        llSay(0, "glow_face0 " + PfGlow(0, 1.0));
        llSay(0, "glow_clamp_high " + PfGlow(ALL_SIDES, 2.0));
        llSay(0, "glow_clamp_low " + PfGlow(ALL_SIDES, -1.0));
        llSay(0, "glow_face_past " + PfGlow(6, 0.5));
        llSay(0, "fullbright_allsides " + PfFb(ALL_SIDES, 1));
        llSay(0, "fullbright_face4 " + PfFb(4, 0));
        llSay(0, "fullbright_nonzero " + PfFb(ALL_SIDES, 7));
        llSay(0, "fullbright_face_past " + PfFb(6, 1));
        llSay(0, "bumpshiny_allsides " + PfBs(ALL_SIDES, 3, 5));
        llSay(0, "bumpshiny_face0 " + PfBs(0, 0, 31));
        llSay(0, "bumpshiny_shiny_past " + PfBs(ALL_SIDES, 4, 3));
        llSay(0, "bumpshiny_bump_mask " + PfBs(ALL_SIDES, 1, 63));
        llSay(0, "bumpshiny_face_past " + PfBs(6, 1, 1));
        llSay(0, "texgen_allsides_planar " + PfTg(ALL_SIDES, 1));
        llSay(0, "texgen_allsides_default " + PfTg(ALL_SIDES, 0));
        llSay(0, "texgen_face4 " + PfTg(4, 1));
        llSay(0, "texgen_face_past " + PfTg(6, 1));
        llSay(0, "iwalpha_allsides " + PfIw(ALL_SIDES, 0.5));
        llSay(0, "iwalpha_face0 " + PfIw(0, 0.25));
        llSay(0, "iwalpha_clamp " + PfIw(ALL_SIDES, 1.5));
        llSay(0, "normal_allsides " + PfNm(ALL_SIDES, "00000000-0000-0000-0000-0000503000a1", <2.0,2.0,0.0>, <0.5,0.5,0.0>, 0.5));
        llSay(0, "normal_face0 " + PfNm(0, "", <1.0,1.0,0.0>, <0.0,0.0,0.0>, 0.0));
        llSay(0, "normal_badtype " + PfNmBad());
        llSay(0, "specular_allsides " + PfSp(ALL_SIDES, "00000000-0000-0000-0000-0000503000a1", <2.0,2.0,0.0>, <0.5,0.5,0.0>, 0.5, <0.25,0.5,0.75>, 128, 64));
        llSay(0, "specular_face0 " + PfSp(0, "", <1.0,1.0,0.0>, <0.0,0.0,0.0>, 0.0, <1.0,1.0,1.0>, 255, 0));
        llSay(0, "alphamode_allsides " + PfAm(ALL_SIDES, 3, 255));
        llSay(0, "alphamode_face0 " + PfAm(0, 1, 128));
        llSay(0, "alphamode_mode_past " + PfAm(ALL_SIDES, 4, 0));
        llSay(0, "alphamode_cutoff_past " + PfAm(ALL_SIDES, 1, 256));
        llSay(0, "rendermaterial_allsides " + PfRm(ALL_SIDES, "00000000-0000-0000-0000-0000503000a3"));
        llSay(0, "rendermaterial_face0 " + PfRm(0, "00000000-0000-0000-0000-0000503000a4"));
        llSay(0, "rendermaterial_nil " + PfRm(ALL_SIDES, "00000000-0000-0000-0000-000000000000"));
        llSay(0, "rendermaterial_face_past " + PfRm(6, "00000000-0000-0000-0000-0000503000a3"));
        llSay(0, "gltfb_allsides " + PfGb(ALL_SIDES, "ppftex", <2.0,2.0,0.0>, <0.5,0.5,0.0>, 0.25, <0.25,0.5,0.75>, 0.75, 1, 0.5, 1));
        llSay(0, "gltfb_face0 " + PfGb(0, "", <1.0,1.0,0.0>, <0.0,0.0,0.0>, 0.0, <1.0,1.0,1.0>, 1.0, 0, 0.0, 0));
        llSay(0, "gltfb_clamp " + PfGb(ALL_SIDES, "ppftex", <20000.0,20000.0,0.0>, <3.0,-3.0,0.0>, 0.0, <1.0,1.0,1.0>, 1.0, 1, 0.0, 1));
        llSay(0, "gltfb_face_past " + PfGb(6, "ppftex", <1.0,1.0,0.0>, <0.0,0.0,0.0>, 0.0, <1.0,1.0,1.0>, 1.0, 0, 0.0, 0));
        llSay(0, "gltfb_negative_face " + PfGb(-2, "ppftex", <1.0,1.0,0.0>, <0.0,0.0,0.0>, 0.0, <1.0,1.0,1.0>, 1.0, 0, 0.0, 0));
        llSay(0, "gltf_normal_allsides " + PfGn(ALL_SIDES, "ppftex", <3.0,3.0,0.0>, <0.25,0.25,0.0>, 1.5));
        llSay(0, "gltf_normal_face0 " + PfGn(0, "00000000-0000-0000-0000-0000503000a3", <1.0,1.0,0.0>, <0.0,0.0,0.0>, 0.0));
        llSay(0, "gltf_metal_allsides " + PfGm(ALL_SIDES, "ppftex", <1.0,1.0,0.0>, <0.0,0.0,0.0>, 0.0, 0.25, 0.75));
        llSay(0, "gltf_metal_face0 " + PfGm(0, "00000000-0000-0000-0000-0000503000a4", <1.0,1.0,0.0>, <0.0,0.0,0.0>, 0.0, 1.0, 0.0));
        llSay(0, "gltf_emissive_allsides " + PfGe(ALL_SIDES, "ppftex", <1.0,1.0,0.0>, <0.0,0.0,0.0>, 0.0, <0.5,0.25,0.75>));
        llSay(0, "gltf_emissive_face0 " + PfGe(0, "00000000-0000-0000-0000-0000503000a3", <1.0,1.0,0.0>, <0.0,0.0,0.0>, 0.0, <0.0,0.0,0.0>));
        llSay(0, "final_color " + PFG([18, 0]) + " / " + PFG([18, 4]));
        llSay(0, "final_texture " + PFG([17, 0]) + " / " + PFG([17, 4]));
        llSay(0, "final_glow " + PFG([25, ALL_SIDES]));
        llSay(0, "final_fullbright " + PFG([20, ALL_SIDES]));
        llSay(0, "final_bumpshiny " + PFG([19, ALL_SIDES]));
        llSay(0, "final_texgen " + PFG([22, ALL_SIDES]));
        llSay(0, "final_rendermaterial " + PFG([49, ALL_SIDES]));
    }
}
