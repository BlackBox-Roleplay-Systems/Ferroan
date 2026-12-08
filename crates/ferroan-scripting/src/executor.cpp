// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: GPL-3.0-or-later
//
// C++ shim over Linden's Executor. This is the D13 exception in D123.
// It is GPL-3.0-or-later and links the MIT engine. It does not go back
// into that tree. The Rust crate calls only the functions in
// ferroan_executor.h.
//
// The rotation family (Q338) follows three sources and keeps their notices.
//
// Cite Source/Phlox.ScriptEngine/LSLSystemAPI.cs 1389-1478 (llRot2Euler
// through llAxisAngle2Rot) at OpenSim-NGC/OpenSim-Tranquillity
// @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a, whose header reads:
//
// Copyright (c) InWorldz Halcyon Developers
// Copyright (c) Contributors, http://opensimulator.org/
//
// Ported from LSL_Api.cs
// Massively adapted by InWorldz, LLC in March 2011
//
// Copyright (c) 2015, InWorldz Halcyon Developers
// All rights reserved.
//
// Redistribution and use in source and binary forms, with or without
// modification, are permitted provided that the following conditions are met:
//
//   * Redistributions of source code must retain the above copyright notice, this
//     list of conditions and the following disclaimer.
//
//   * Redistributions in binary form must reproduce the above copyright notice,
//     this list of conditions and the following disclaimer in the documentation
//     and/or other materials provided with the distribution.
//
//   * Neither the name of halcyon nor the names of its
//     contributors may be used to endorse or promote products derived from
//     this software without specific prior written permission.
//
// THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
// AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
// IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
// DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE
// FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
// DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR
// SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER
// CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY,
// OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
// OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
//
// The full Halcyon terms are also in licenses/Halcyon.txt.
//
// Cite OpenMetaverse.Types/Vector3.cs (Length, LengthSquared, Normalize,
// Cross, Dot and operator* with a Quaternion) and OpenMetaverse.Types/
// Quaternion.cs (LengthSquared, Normalize and CreateFromAxisAngle) at
// OpenSim-NGC/libopenmetaverse @ a3596616c1c8cf23d2cfb9c71e0b0b4dd36d7d6b,
// the OpenMetaverse build the pin ships (NuGet UtopiaSkye.OpenMetaverse
// 1.2.9), whose header reads:
//
// Copyright (c) 2006-2016, openmetaverse.co
// All rights reserved.
//
// - Redistribution and use in source and binary forms, with or without
//   modification, are permitted provided that the following conditions are met:
//
// - Redistributions of source code must retain the above copyright notice, this
//   list of conditions and the following disclaimer.
// - Neither the name of the openmetaverse.co nor the names
//   of its contributors may be used to endorse or promote products derived from
//   this software without specific prior written permission.
//
// THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
// AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
// IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE
// ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT OWNER OR CONTRIBUTORS BE
// LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR
// CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF
// SUBSTITUTE GOODS OR SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS
// INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN
// CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE)
// ARISING IN ANY WAY OUT OF THE USE OF THIS SOFTWARE, EVEN IF ADVISED OF THE
// POSSIBILITY OF SUCH DAMAGE.
//
// The full OpenMetaverse terms are also in
// licenses/OpenMetaverse-BSD-3-Clause.txt.
//
// Ferroan changes: the translation is new C++ code, not a copy of the C# —
// each body is the same formula with the same float32 and double steps and
// the same narrowing casts, and docs/found/Q338.md records the comparison.

#define LUA_USE_LONGJMP 1
#ifndef FERROAN_SLUA_CPP_LINKAGE
#define LUA_API extern "C"
#define LUACODE_API extern "C"
#endif

#include "ferroan_executor.h"

#include "lua.h"
#include "lualib.h"
#include "llsl.h"
// LSLCompiler.cpp defines luau_lsl_compile_asset with C++ linkage. That file
// does not include luacode.h, so the library's LUACODE_API does not apply.
// Hide the header's extern "C" declaration and declare the C++ symbol.
#define luau_lsl_compile_asset luau_lsl_compile_asset_c_decl
#include "luacode.h"
#undef luau_lsl_compile_asset
extern char *luau_lsl_compile_asset(const char *source, size_t size, uint32_t api_version, size_t *outsize,
                                    bool *is_error);

#include "Luau/BytecodeHeader.h"
#include "Luau/Compiler.h"
#include "Luau/Executor.h"
#include "Luau/LSLBuiltins.h"
#include "Luau/Script.h"

#if defined(_M_IX86) || defined(_M_X64)
// MSVC's CPUID for the rotation arithmetic probe below. MSVC defines
// _M_IX86 on the x86 target only; the x64 target defines _M_X64 (and
// _M_AMD64), and ARM64 defines neither, where the probe answers false.
#include <intrin.h>
#endif

#include <atomic>
#include <cmath>
#include <cstddef>
#include <cstdint>
#include <cstdlib>
#include <cstring>
#include <exception>
#include <limits>
#include <memory>
#include <mutex>
#include <string>
#include <thread>
#include <vector>

using Luau::Executor::HandlerRunStatus;
using Luau::Executor::HostCallbacks;
using Luau::Executor::IEnvironment;
using Luau::Executor::IImage;
using Luau::Executor::ImageConfig;
using Luau::Executor::InterruptInstallPolicy;
using Luau::Executor::Provisioner;
using Luau::Executor::RunResult;
using Luau::Executor::RunWindow;
using Luau::Executor::Script;
using Luau::Executor::ScriptConfig;
using Luau::Executor::kDefaultMemoryLimit;

namespace {

struct State {
    // Destroy the environment before the provisioner. Member order is the
    // reverse of destruction, so the environment is declared last.
    std::shared_ptr<Provisioner<Script>> provisioner;
    std::shared_ptr<IEnvironment> environment;
    bool used = false;
};

struct FreeBuf {
    char *bytes = nullptr;
    ~FreeBuf() { std::free(bytes); }
};

void write_err(char *err, size_t cap, const char *msg, size_t len) {
    if (err == nullptr || cap == 0) {
        return;
    }
    size_t n = 0;
    if (msg != nullptr) {
        while (n + 1 < cap && n < len && msg[n] != '\0') {
            err[n] = msg[n];
            n += 1;
        }
    }
    err[n] = '\0';
}

void write_cstr(char *err, size_t cap, const char *msg) {
    size_t len = 0;
    if (msg != nullptr) {
        while (msg[len] != '\0' && len < 4096) {
            len += 1;
        }
    }
    write_err(err, cap, msg, len);
}

// Defined with the memory host functions. Ordinary eval, the memory image and
// the default-script run all install it, so `ll.GetMemoryLimit` is the default
// on a base state and on a running script.
void populate_memory(IEnvironment &, lua_State *);

} // namespace

extern "C" FerroanExecutor *ferroan_executor_open(void) {
    try {
        // Default becomes Threaded when that flag is on, and Threaded starts
        // a library thread. D6 leaves the engine on the script thread, so
        // this open uses Resident. Park and wake run on the script thread.
        // The same memory bindings the instantiated scripts use. GetMemoryLimit
        // does not need a script. Used and free still read an instantiated one.
        HostCallbacks callbacks;
        callbacks.interruptInstallPolicy = InterruptInstallPolicy::Resident;
        callbacks.populateEnvironment = populate_memory;
        auto provisioner = std::make_shared<Provisioner<Script>>(callbacks);
        auto environment = provisioner->createEnvironment(false, 0);
        if (!environment || environment->getBaseState() == nullptr) {
            return nullptr;
        }
        auto state = std::make_unique<State>();
        state->provisioner = std::move(provisioner);
        state->environment = std::move(environment);
        return reinterpret_cast<FerroanExecutor *>(state.release());
    } catch (const std::exception &) {
        return nullptr;
    } catch (...) {
        return nullptr;
    }
}

extern "C" void ferroan_executor_close(FerroanExecutor *vm) {
    delete reinterpret_cast<State *>(vm);
}

extern "C" int ferroan_executor_eval(FerroanExecutor *vm, const uint8_t *chunk, size_t len,
                                     int32_t *result, char *err, size_t err_cap) {
    if (vm == nullptr || result == nullptr) {
        write_cstr(err, err_cap, "missing executor");
        return 1;
    }
    if (chunk == nullptr && len != 0) {
        write_cstr(err, err_cap, "missing chunk");
        return 1;
    }
    if (len > FERROAN_EXECUTOR_CHUNK_BYTES) {
        write_cstr(err, err_cap, "chunk exceeds the byte cap");
        return 1;
    }
    State *state = reinterpret_cast<State *>(vm);
    if (state->environment == nullptr || state->environment->getBaseState() == nullptr) {
        write_cstr(err, err_cap, "missing environment");
        return 1;
    }
    if (state->used) {
        write_cstr(err, err_cap, "the environment already ran its one chunk");
        return 1;
    }
    state->used = true;

    try {
        const char *source = reinterpret_cast<const char *>(chunk);
        if (source == nullptr) {
            source = "";
        }
        size_t bytecode_size = 0;
        FreeBuf bytecode;
        bytecode.bytes = luau_compile(source, len, nullptr, &bytecode_size);
        if (bytecode.bytes == nullptr || bytecode_size == 0) {
            write_cstr(err, err_cap, "compile failed");
            return 1;
        }
        if (static_cast<unsigned char>(bytecode.bytes[0]) == 0) {
            write_err(err, err_cap, bytecode.bytes + 1, bytecode_size - 1);
            return 1;
        }

        lua_State *L = state->environment->getBaseState();
        lua_settop(L, 0);
        int loaded = luau_load(L, "chunk", bytecode.bytes, bytecode_size, 0);
        if (loaded != 0) {
            const char *msg = lua_tolstring(L, -1, nullptr);
            write_cstr(err, err_cap, msg != nullptr ? msg : "load failed");
            lua_settop(L, 0);
            return 1;
        }
        int ran = lua_pcall(L, 0, 1, 0);
        if (ran != 0) {
            const char *msg = lua_tolstring(L, -1, nullptr);
            write_cstr(err, err_cap, msg != nullptr ? msg : "chunk failed");
            lua_settop(L, 0);
            return 1;
        }
        // `lua_tointegerx` accepts a numeric string and truncates a fraction
        // (`lapi.cpp` 468–485). The chunk result has to be an integral number
        // that fits in int32 before that conversion.
        int type = lua_type(L, -1);
        if (type != LUA_TNUMBER && type != LUA_TINTEGER) {
            lua_settop(L, 0);
            write_cstr(err, err_cap, "chunk did not return an integer");
            return 1;
        }
        int is_integer = 0;
        int64_t wide = 0;
        if (type == LUA_TINTEGER) {
            wide = lua_tointeger64(L, -1, &is_integer);
        } else {
            int is_number = 0;
            double number = lua_tonumberx(L, -1, &is_number);
            if (is_number != 0 && std::isfinite(number) && std::trunc(number) == number &&
                number >= static_cast<double>(INT32_MIN) &&
                number <= static_cast<double>(INT32_MAX)) {
                is_integer = 1;
                wide = static_cast<int64_t>(number);
            }
        }
        lua_settop(L, 0);
        if (is_integer == 0 || wide < static_cast<int64_t>(INT32_MIN) ||
            wide > static_cast<int64_t>(INT32_MAX)) {
            write_cstr(err, err_cap, "chunk did not return an integer");
            return 1;
        }
        *result = static_cast<int32_t>(wide);
        return 0;
    } catch (const std::exception &ex) {
        write_cstr(err, err_cap, ex.what());
        return 1;
    } catch (...) {
        write_cstr(err, err_cap, "executor failed");
        return 1;
    }
}

namespace {

struct SayRecord {
    bool have = false;
    bool bad = false;
    bool off_thread = false;
    std::thread::id owner;
    int32_t channel = 0;
    std::string message;
    // `World.StatsReporter.LastReportedSimFPS` and `World.TimeDilation` as
    // the script thread last stored them (LSL_Api.cs 7860-7871).
    float sim_fps = 0.0f;
    float time_dilation = 0.0f;
};

int ll_say(lua_State *L) {
    Script *script = Script::fromLuaState(L);
    if (script == nullptr) {
        return 0;
    }
    auto *record = static_cast<SayRecord *>(script->getHostContext());
    if (record == nullptr || record->have || record->bad) {
        return 0;
    }
    if (std::this_thread::get_id() != record->owner) {
        record->off_thread = true;
        record->bad = true;
        return 0;
    }
    int is_integer = 0;
    int channel = lua_tointegerx(L, 1, &is_integer);
    if (is_integer == 0) {
        record->bad = true;
        return 0;
    }
    if (lua_type(L, 2) != LUA_TSTRING) {
        record->bad = true;
        return 0;
    }
    size_t text_len = 0;
    const char *text = lua_tolstring(L, 2, &text_len);
    if (text == nullptr || text_len > FERROAN_EXECUTOR_CHUNK_BYTES) {
        record->bad = true;
        return 0;
    }
    record->channel = static_cast<int32_t>(channel);
    record->message.assign(text, text_len);
    record->have = true;
    return 0;
}

// `llGetRegionFPS` and `llGetRegionTimeDilation` return `LSL_Float`, the
// float the region stored widened to double. `luaSL_pushfloat` narrows to
// float before the push (llsl.h 111), so the stored value is pushed exactly.
// A run off the owning thread reads nothing and returns 0.
float region_value(lua_State *L, bool fps) {
    Script *script = Script::fromLuaState(L);
    if (script == nullptr) {
        return 0.0f;
    }
    auto *record = static_cast<SayRecord *>(script->getHostContext());
    if (record == nullptr || std::this_thread::get_id() != record->owner) {
        return 0.0f;
    }
    return fps ? record->sim_fps : record->time_dilation;
}

int ll_get_region_fps(lua_State *L) {
    luaSL_pushfloat(L, region_value(L, true));
    return 1;
}

int ll_get_region_time_dilation(lua_State *L) {
    luaSL_pushfloat(L, region_value(L, false));
    return 1;
}

void register_say(lua_State *L, const char *table) {
    lua_getglobal(L, table);
    if (lua_istable(L, -1)) {
        lua_pushcfunction(L, ll_say, "Say");
        lua_rawsetfield(L, -2, "Say");
        lua_pushcfunction(L, ll_get_region_fps, "GetRegionFPS");
        lua_rawsetfield(L, -2, "GetRegionFPS");
        lua_pushcfunction(L, ll_get_region_time_dilation, "GetRegionTimeDilation");
        lua_rawsetfield(L, -2, "GetRegionTimeDilation");
    }
    lua_pop(L, 1);
}

// The F1.1 math family (Q335). Phlox at Pin10 declares every call in
// LSLSystemAPI.cs 1365-1383 as (float)Math.X of float arguments: the
// argument narrows to float first, the math call runs on the widened double,
// and the result narrows back to float. The engine's own builtins
// (VM/src/lll.cpp) differ from that in five places: Sin, Cos and Tan pass
// the raw double through without the float narrowing; Log and Log10 return 0
// for a non-positive argument instead of -Infinity and NaN; Atan2 maps every
// infinity pair to NaN and a -0 result to +0; Pow maps a base of -1 with an
// infinite exponent to NaN and a -0 result to +0; and Fabs keeps the sign of
// -0 where Math.Abs(float) returns +0. These replacements follow Phlox.
// .NET 10 and the platform libm agree bit for bit on every case the
// recording in fixtures/script-oracle/expr.txt names (docs/found/Q335.md).
// luaSL_pushfloat narrows the double result to float before the push
// (llsl.h 111), which is the (float) cast of the C# line. The argument is
// narrowed with (float)luaL_checknumber, the same narrowing the engine's own
// Atan2, Sqrt, Pow, Log, Log10, Acos, Asin and Fabs builtins apply.

int ll_sin(lua_State *L) {
    float f = (float)luaL_checknumber(L, 1);
    luaSL_pushfloat(L, std::sin((double)f));
    return 1;
}

int ll_cos(lua_State *L) {
    float f = (float)luaL_checknumber(L, 1);
    luaSL_pushfloat(L, std::cos((double)f));
    return 1;
}

int ll_tan(lua_State *L) {
    float f = (float)luaL_checknumber(L, 1);
    luaSL_pushfloat(L, std::tan((double)f));
    return 1;
}

int ll_atan2(lua_State *L) {
    // Phlox: (float)Math.Atan2(y, x). A NaN argument is NaN, an infinity
    // pair keeps the libm quadrant (atan2(+inf, +inf) is +pi/4), and
    // atan2(-0, -0) stays -pi; .NET 10 and the platform libm agree on all
    // three, so no special case is written here.
    float y = (float)luaL_checknumber(L, 1);
    float x = (float)luaL_checknumber(L, 2);
    luaSL_pushfloat(L, std::atan2((double)y, (double)x));
    return 1;
}

int ll_sqrt(lua_State *L) {
    // Phlox: (float)Math.Sqrt(f). A negative argument is NaN and NaN stays
    // NaN. The call is not substituted with a quiet NaN: .NET's Math.Sqrt
    // runs the hardware sqrt with no domain check, and the platform call
    // runs the same hardware, so the two return the same NaN bits on every
    // platform — the sign-set one on Linux x86-64 (float32 0xffc00000, the
    // bits the pinned llSqrt(-1) returns, measured against the built pin's
    // LSLSystemAPI on .NET 10.0.114; docs/found/Q335.md) and the positive
    // default NaN on ARM64. A substituted positive NaN would differ from
    // the pin on x86-64.
    //
    // The direct call has one side effect the pin's managed call does not
    // expose: glibc's sqrt raises the masked FE_INVALID flag and leaves
    // errno = EDOM on a negative argument (measured on this platform). The
    // flag is masked by default, changes no computation, and the pin's own
    // hardware sqrt on the same platform raises the same flag — the equal
    // bits are the proof. errno is thread-local to this one script thread,
    // and nothing on it — neither the pinned engine nor Ferroan's Rust host
    // — reads errno except after a failing libc call, so the residue cannot
    // change an observable result. A per-architecture NaN constant table
    // that avoided the flag would restate the hardware's behaviour and be
    // wrong wherever the two parts disagree; the call is the port.
    float f = (float)luaL_checknumber(L, 1);
    luaSL_pushfloat(L, std::sqrt((double)f));
    return 1;
}

int ll_pow(lua_State *L) {
    // Phlox: (float)Math.Pow(b, e). pow(0, 0) is 1, pow(0, -1) is
    // +Infinity, a negative base with a fractional exponent is NaN, and
    // pow(-1, +-inf) is 1; .NET 10 follows the C99 rules the platform libm
    // follows, so the plain call is the port.
    float b = (float)luaL_checknumber(L, 1);
    float e = (float)luaL_checknumber(L, 2);
    luaSL_pushfloat(L, std::pow((double)b, (double)e));
    return 1;
}

int ll_acos(lua_State *L) {
    // Phlox: (float)Math.Acos(f). Outside [-1, 1] the result is NaN, as
    // .NET and the C99 domain rules agree.
    float f = (float)luaL_checknumber(L, 1);
    double result = (f < -1.0f || f > 1.0f) ? std::numeric_limits<double>::quiet_NaN()
                                            : std::acos((double)f);
    luaSL_pushfloat(L, result);
    return 1;
}

int ll_asin(lua_State *L) {
    // Phlox: (float)Math.Asin(f). Outside [-1, 1] the result is NaN, as
    // .NET and the C99 domain rules agree.
    float f = (float)luaL_checknumber(L, 1);
    double result = (f < -1.0f || f > 1.0f) ? std::numeric_limits<double>::quiet_NaN()
                                            : std::asin((double)f);
    luaSL_pushfloat(L, result);
    return 1;
}

int ll_log(lua_State *L) {
    // Phlox: (float)Math.Log(f). log(0) is -Infinity, a negative argument
    // is NaN, and NaN stays NaN. The negative branch keeps the NaN the pin
    // returns instead of the platform call's: .NET's Math.Log answers a
    // negative argument with its own positive quiet NaN (double
    // 0x7ff8000000000000, float32 0x7fc00000) — not the managed Double.NaN
    // constant, which is the sign-set 0xfff8000000000000 on these runtimes —
    // while glibc's log on Linux x86-64 returns the sign-set NaN (float32
    // 0xffc00000). The pinned llLog(-1) returns 0x7fc00000, measured against
    // the built pin's LSLSystemAPI with constant and runtime arguments on
    // runtimes 10.0.14 and 10.0.15 (docs/found/Q335.md fifth pass,
    // fixtures/script-oracle/expr-bits.txt), so a direct std::log would
    // diverge from Phlox here and the substitution is the port.
    float f = (float)luaL_checknumber(L, 1);
    double result = (f > 0.0f) ? std::log((double)f)
                               : ((f == 0.0f) ? -std::numeric_limits<double>::infinity()
                                              : std::numeric_limits<double>::quiet_NaN());
    luaSL_pushfloat(L, result);
    return 1;
}

int ll_log10(lua_State *L) {
    // Phlox: (float)Math.Log10(f). The same domain rules as Log.
    float f = (float)luaL_checknumber(L, 1);
    double result = (f > 0.0f) ? std::log10((double)f)
                               : ((f == 0.0f) ? -std::numeric_limits<double>::infinity()
                                              : std::numeric_limits<double>::quiet_NaN());
    luaSL_pushfloat(L, result);
    return 1;
}

int ll_fabs(lua_State *L) {
    // Phlox: Math.Abs(f) on the float. Math.Abs(-0.0f) is +0.0f on .NET 10,
    // which is what fabs gives; fabs(NaN) is NaN.
    float f = (float)luaL_checknumber(L, 1);
    luaSL_pushfloat(L, std::fabs((double)f));
    return 1;
}

int ll_abs(lua_State *L) {
    // Phlox: i == int.MinValue ? i : Math.Abs(i) (LSLSystemAPI.cs 1371).
    // The engine's own Abs builtin already does this; the replacement keeps
    // the one contract in one place. luaL_checkinteger returns an int, the
    // LSL integer width, as the engine's builtin reads it.
    int val = luaL_checkinteger(L, 1);
    if (val == std::numeric_limits<int>::min()) {
        luaSL_pushnativeinteger(L, val);
        return 1;
    }
    luaSL_pushnativeinteger(L, val < 0 ? -val : val);
    return 1;
}

void register_math(lua_State *L, const char *table) {
    lua_getglobal(L, table);
    if (lua_istable(L, -1)) {
        lua_pushcfunction(L, ll_sin, "Sin");
        lua_rawsetfield(L, -2, "Sin");
        lua_pushcfunction(L, ll_cos, "Cos");
        lua_rawsetfield(L, -2, "Cos");
        lua_pushcfunction(L, ll_tan, "Tan");
        lua_rawsetfield(L, -2, "Tan");
        lua_pushcfunction(L, ll_atan2, "Atan2");
        lua_rawsetfield(L, -2, "Atan2");
        lua_pushcfunction(L, ll_sqrt, "Sqrt");
        lua_rawsetfield(L, -2, "Sqrt");
        lua_pushcfunction(L, ll_pow, "Pow");
        lua_rawsetfield(L, -2, "Pow");
        lua_pushcfunction(L, ll_acos, "Acos");
        lua_rawsetfield(L, -2, "Acos");
        lua_pushcfunction(L, ll_asin, "Asin");
        lua_rawsetfield(L, -2, "Asin");
        lua_pushcfunction(L, ll_log, "Log");
        lua_rawsetfield(L, -2, "Log");
        lua_pushcfunction(L, ll_log10, "Log10");
        lua_rawsetfield(L, -2, "Log10");
        lua_pushcfunction(L, ll_fabs, "Fabs");
        lua_rawsetfield(L, -2, "Fabs");
        lua_pushcfunction(L, ll_abs, "Abs");
        lua_rawsetfield(L, -2, "Abs");
    }
    lua_pop(L, 1);
}

// The F1.1 math family installs into both builtin tables from this one
// setup (Q335). The default-script run (populate_say) and the scheduled
// script run (populate_print, which both quanta entry points share) each
// call it, so a scheduled script and a default script resolve the twelve
// Phlox lines the same way and the installation sits in one place.
void populate_math(IEnvironment &, lua_State *L) {
    register_math(L, "ll");
    register_math(L, "llcompat");
}

// The F1.4 rotation family (Q338). Phlox declares the eight calls at
// LSLSystemAPI.cs 1389-1478 of Pin10
// 7dbaf74dd6d4c520d31875b7e37a31fade29323a, and the Vector3 and Quaternion
// they use are the OpenMetaverse types of the build the pin ships
// (libopenmetaverse a3596616c1c8cf23d2cfb9c71e0b0b4dd36d7d6b, NuGet
// UtopiaSkye.OpenMetaverse 1.2.9): Vector3.cs 1557-1582 (operator* with a
// Quaternion), 195-222 (Length, LengthSquared), 816-845 (Normalize),
// 708-714 (Cross) and 746-749 (Dot); Quaternion.cs 1077-1103 (Normalize),
// 769-779 (CreateFromAxisAngle) and 1468 (Identity). The engine declares all
// eight in builtins.txt but implements none of them, so these install into
// the `ll` and `llcompat` tables.
//
// The arithmetic follows the C# line for line: float32 wherever the C# type
// is float, double wherever the C# local is double, and the narrowing casts
// where the C# casts. The OpenMetaverse types the bodies call branch on
// Sse41.IsSupported, and the branch decides the normalize arithmetic, so the
// port answers the same question the same way and runs the branch the host
// takes. The SSE4.1 path divides each component by the square root, and
// Quaternion's Normalize sums the four squares pairwise, as
// Sse41.DotProduct(0xff) does, which differs from a left-to-right sum by an
// ulp near a unit length. The scalar path multiplies by 1/sqrt and sums the
// squares left to right (Vector3.cs 835-844 and 251-267, Quaternion.cs
// 1092-1102 and 256-257). Vector3's length sums (x*x + y*y) + z*z on both
// paths: its fourth lane is zero, so the SSE4.1 dot product collapses to the
// order the scalar expression reads. Both paths answer a failed guard the
// same way, the zero vector for a Vector3 and Identity for a Quaternion.
// The oracle records each branch from the pin into
// fixtures/script-oracle/rot-bits-sse41.txt and rot-bits-scalar.txt, and
// tests/expr_rot.rs compares against the recording of the branch the port
// runs. Every rounding point is its own statement so no compiler can
// contract a multiply into an FMA add and change the bits.
// docs/found/Q338.md records the fuzz compare of this port against compiled
// pinned C#: 4000 random inputs per family, no value difference, NaN
// payloads the only exception (both engines say "NaN" for every payload).

namespace {

// The pin's Sse41.IsSupported answer for this host. C# reads it from the
// CPU once per process; the port reads it the same way and caches it.
// x86 and x86-64 probe the CPU; every other architecture answers false, as
// Sse41.IsSupported does there, and the pin runs its scalar path.
bool rot_detect_sse41() {
#if defined(__x86_64__) || defined(__i386__)
    // GCC and Clang, the Linux, macOS and Windows Gnu builds: the CPU
    // indicator answers; its constructor initializes it.
    return __builtin_cpu_supports("sse4.1") != 0;
#elif defined(_M_IX86) || defined(_M_X64)
    // MSVC, the x86 and the x64 target: CPUID leaf 1, ECX bit 19, the bit
    // Sse41.IsSupported reads. The x64 target defines _M_X64 and not
    // _M_IX86, so a probe gated on _M_IX86 alone ran the x64 build scalar
    // while the pinned C# on the same CPU took its SSE4.1 branch.
    int info[4] = {0, 0, 0, 0};
    __cpuid(info, 1);
    return (info[2] & (1 << 19)) != 0;
#else
    return false;
#endif
}

// -1 answers from the host, 0 forces the scalar path and 1 forces the
// SSE4.1 path, which tests/expr_rot_scalar.rs does so one host exercises
// both recordings. Relaxed: every read answers one of the two valid
// selections, and the selector is a plain int.
std::atomic<int> rot_arithmetic_force{-1};

bool rot_use_sse41() {
    int forced = rot_arithmetic_force.load(std::memory_order_relaxed);
    if (forced >= 0) {
        return forced != 0;
    }
    // The magic static initializes the host answer once, on first use,
    // whichever thread gets there first.
    static const bool host = rot_detect_sse41();
    return host;
}

}  // namespace

extern "C" int ferroan_executor_rotation_arithmetic(void) { return rot_use_sse41() ? 1 : 0; }

extern "C" void ferroan_executor_rotation_arithmetic_force(int path) {
    rot_arithmetic_force.store((path == 0 || path == 1) ? path : -1, std::memory_order_relaxed);
}

struct RotVec {
    float x;
    float y;
    float z;
};

struct RotQuat {
    float x;
    float y;
    float z;
    float w;
};

// Vector3 operator*(Vector3, Quaternion), Vector3.cs 1557-1582: every
// product and sum is float32, left to right, and the quaternion is used as
// it is, without normalizing.
RotVec rot_vec_mul_quat(RotVec v, RotQuat r) {
    float x2 = r.x + r.x;
    float y2 = r.y + r.y;
    float z2 = r.z + r.z;
    float wx2 = r.w * x2;
    float wy2 = r.w * y2;
    float wz2 = r.w * z2;
    float xx2 = r.x * x2;
    float xy2 = r.x * y2;
    float xz2 = r.x * z2;
    float yy2 = r.y * y2;
    float yz2 = r.y * z2;
    float zz2 = r.z * z2;

    float a = 1.0f - yy2;
    a = a - zz2;
    float t1 = v.x * a;
    float b = xy2 - wz2;
    float t2 = v.y * b;
    float c = xz2 + wy2;
    float t3 = v.z * c;
    float rx = t1 + t2;
    rx = rx + t3;

    float d = xy2 + wz2;
    float u1 = v.x * d;
    float e = 1.0f - xx2;
    e = e - zz2;
    float u2 = v.y * e;
    float g = yz2 - wx2;
    float u3 = v.z * g;
    float ry = u1 + u2;
    ry = ry + u3;

    float h = xz2 - wy2;
    float w1 = v.x * h;
    float i = yz2 + wx2;
    float w2 = v.y * i;
    float j = 1.0f - xx2;
    j = j - yy2;
    float w3 = v.z * j;
    float rz = w1 + w2;
    rz = rz + w3;

    return RotVec{rx, ry, rz};
}

// Vector3.LengthSquared and Length (Vector3.cs 208-222): the squares sum
// left to right in float32 on both branches. The SSE4.1 path loads a fourth
// zero lane, so its pairwise sum is this same order, and the scalar path
// (Vector3.cs 221) reads in this order.
float rot_len_sq(RotVec v) {
    float p = v.x * v.x;
    float q = v.y * v.y;
    float s = v.z * v.z;
    return (p + q) + s;
}

float rot_len(RotVec v) {
    return std::sqrt(rot_len_sq(v));
}

// Vector3.Normalize (Vector3.cs 816-845), the static the bodies call and the
// instance at 225-268 with the same arithmetic: both branches guard a length
// squared above 1e-6 and answer the zero vector when it fails, which a NaN
// length squared also takes. The SSE4.1 path (818-834) divides each
// component by the square root; the scalar path (835-844) computes
// 1/sqrt and multiplies it into each component, and the instance form
// (251-267) multiplies the components in place. Which branch runs is the
// host's Sse41 answer, as in C#.
RotVec rot_vec_normalize(RotVec v) {
    float ls = rot_len_sq(v);
    if (ls > 1e-6f) {
        float s = std::sqrt(ls);
        if (rot_use_sse41()) {
            return RotVec{v.x / s, v.y / s, v.z / s};
        }
        float f = 1.0f / s;
        return RotVec{v.x * f, v.y * f, v.z * f};
    }
    return RotVec{0.0f, 0.0f, 0.0f};
}

// Quaternion.Normalize (Quaternion.cs 1077-1103): both branches guard above
// 1e-6 and return Identity (Quaternion.cs 1468) when the guard fails. The
// SSE4.1 path (1079-1090) sums the four squares pairwise, as
// Sse41.DotProduct(0xff) does, and divides by the square root. The scalar
// path (1092-1102) sums them left to right through LengthSquared
// (Quaternion.cs 256-257) — ((x*x + y*y) + z*z) + w*w, an ulp from the
// pairwise sum near a unit length — computes 1/sqrt and multiplies it into
// each component.
RotQuat rot_quat_normalize(RotQuat q) {
    float px = q.x * q.x;
    float py = q.y * q.y;
    float pz = q.z * q.z;
    float pw = q.w * q.w;
    if (rot_use_sse41()) {
        float ls = (px + py) + (pz + pw);
        if (ls > 1e-6f) {
            float s = std::sqrt(ls);
            return RotQuat{q.x / s, q.y / s, q.z / s, q.w / s};
        }
        return RotQuat{0.0f, 0.0f, 0.0f, 1.0f};
    }
    float ls = ((px + py) + pz) + pw;
    if (ls > 1e-6f) {
        float f = 1.0f / std::sqrt(ls);
        return RotQuat{q.x * f, q.y * f, q.z * f, q.w * f};
    }
    return RotQuat{0.0f, 0.0f, 0.0f, 1.0f};
}

// Quaternion.CreateFromAxisAngle (Quaternion.cs 769-779): the angle halves
// in float32, the axis runs through the instance Normalize (Vector3.cs
// 225-268: the same 1e-6 guard, the branch the host takes, and the zero
// vector on failure), the normalized axis scales by the sine of the half
// angle, and the cosine of the half angle is the w. .NET's MathF and the
// platform sin and cos agree bit for bit on the fuzz set
// (docs/found/Q338.md). The float arguments take <cmath>'s float
// overloads: std::sin(float) and std::cos(float) are what the C++ standard
// declares, where std::sinf and std::cosf are not, and the region image's
// Bookworm headers reject them (docs/found/Q338.md).
RotQuat rot_create_from_axis_angle(RotVec axis, float angle) {
    angle = angle * 0.5f;
    float s = std::sin(angle);
    axis = rot_vec_normalize(axis);
    float ax = axis.x * s;
    float ay = axis.y * s;
    float az = axis.z * s;
    float c = std::cos(angle);
    return RotQuat{ax, ay, az, c};
}

// Math.Max(-1.0, Math.Min(1.0, x)) as llRotBetween writes it: .NET's
// Math.Min and Math.Max answer NaN when either argument is NaN (measured on
// .NET 10.0.114), which std::min and std::max do not - std::max(-1.0, NaN)
// is -1.0 - so the clamp is written out to carry .NET's semantics.
double rot_clamp_unit(double x) {
    if (std::isnan(x)) {
        return std::numeric_limits<double>::quiet_NaN();
    }
    double smaller = (x < 1.0) ? x : 1.0;
    return (smaller > -1.0) ? smaller : -1.0;
}

int ll_rot2euler(lua_State *L) {
    const float *rq = luaSL_checkquaternion(L, 1);
    RotQuat r{rq[0], rq[1], rq[2], rq[3]};
    // Phlox (LSLSystemAPI.cs 1389-1401): rotate <0,0,1>; the length is a
    // float32 square root widened to double; a zero length answers
    // Vector3.Zero. The x angle clamps to 0 when the sine of the pitch is
    // within 1e-6 of +-1, then the pitch and yaw come from the twice
    // counter-rotated <1,0,0>. Every Math call runs on the double and the
    // results narrow with the C# casts.
    RotVec v = rot_vec_mul_quat(RotVec{0.0f, 0.0f, 1.0f}, r);
    double m = rot_len(v);
    if (m == 0.0) {
        lua_pushvector(L, 0.0f, 0.0f, 0.0f);
        return 1;
    }
    float neg_y = -v.y;
    double x = std::atan2((double)neg_y, (double)v.z);
    double sin = (double)v.x / m;
    if (sin < -0.999999 || sin > 0.999999) {
        x = 0.0;
    }
    double y = std::asin(sin);
    RotQuat q1{(float)std::sin(-x / 2.0), 0.0f, 0.0f, (float)std::cos(-x / 2.0)};
    RotQuat q2{0.0f, (float)std::sin(-y / 2.0), 0.0f, (float)std::cos(-y / 2.0)};
    RotVec t = rot_vec_mul_quat(RotVec{1.0f, 0.0f, 0.0f}, r);
    t = rot_vec_mul_quat(t, q1);
    t = rot_vec_mul_quat(t, q2);
    lua_pushvector(L, (float)x, (float)y, (float)std::atan2((double)t.y, (double)t.x));
    return 1;
}

int ll_euler2rot(lua_State *L) {
    const float *vv = luaL_checkvector(L, 1);
    RotVec v{vv[0], vv[1], vv[2]};
    // Phlox (LSLSystemAPI.cs 1404-1411): each half angle is a float32
    // division widened to double, the cos and sin run on the double, the
    // half-angle product sums in double and narrows per component, then
    // Quaternion.Normalize.
    double c1 = std::cos((double)(v.x / 2.0f));
    double c2 = std::cos((double)(v.y / 2.0f));
    double c3 = std::cos((double)(v.z / 2.0f));
    double s1 = std::sin((double)(v.x / 2.0f));
    double s2 = std::sin((double)(v.y / 2.0f));
    double s3 = std::sin((double)(v.z / 2.0f));
    double p = s1 * c2;
    p = p * c3;
    double q = c1 * s2;
    q = q * s3;
    double t0 = p + q;
    p = c1 * s2;
    p = p * c3;
    q = s1 * c2;
    q = q * s3;
    double t1 = p - q;
    p = s1 * s2;
    p = p * c3;
    q = c1 * c2;
    q = q * s3;
    double t2 = p + q;
    p = c1 * c2;
    p = p * c3;
    q = s1 * s2;
    q = q * s3;
    double t3 = p - q;
    RotQuat rot{(float)t0, (float)t1, (float)t2, (float)t3};
    rot = rot_quat_normalize(rot);
    luaSL_pushquaternion(L, rot.x, rot.y, rot.z, rot.w);
    return 1;
}

int ll_axes2rot(lua_State *L) {
    const float *fv = luaL_checkvector(L, 1);
    RotVec fwd{fv[0], fv[1], fv[2]};
    const float *lv = luaL_checkvector(L, 2);
    RotVec left{lv[0], lv[1], lv[2]};
    const float *uv = luaL_checkvector(L, 3);
    RotVec up{uv[0], uv[1], uv[2]};
    // Phlox (LSLSystemAPI.cs 1414-1442): the trace is the first two float
    // sums widened and +1.0 added in double; the tr >= 1 branch and the
    // three branch cuts below it are as written, with the 0.5/s and 0.25/s
    // divisions in float32 and the square roots in double.
    float sum = (fwd.x + left.y) + up.z;
    double tr = (double)sum + 1.0;
    if (tr >= 1.0) {
        float s = 0.5f / (float)std::sqrt(tr);
        float m1 = left.z - up.y;
        float m2 = up.x - fwd.z;
        float m3 = fwd.y - left.x;
        luaSL_pushquaternion(L, m1 * s, m2 * s, m3 * s, 0.25f / s);
        return 1;
    }
    float maxv = (left.y > up.z) ? left.y : up.z;
    if ((double)maxv < (double)fwd.x) {
        float inner = fwd.x - (left.y + up.z);
        float s = (float)std::sqrt((double)inner + 1.0);
        float x = s * 0.5f;
        s = 0.5f / s;
        float m1 = fwd.y + left.x;
        float m2 = up.x + fwd.z;
        float m3 = left.z - up.y;
        luaSL_pushquaternion(L, x, m1 * s, m2 * s, m3 * s);
        return 1;
    }
    if ((double)maxv == (double)left.y) {
        float inner = left.y - (up.z + fwd.x);
        float s = (float)std::sqrt((double)inner + 1.0);
        float y = s * 0.5f;
        s = 0.5f / s;
        float m1 = fwd.y + left.x;
        float m2 = left.z + up.y;
        float m3 = up.x - fwd.z;
        luaSL_pushquaternion(L, m1 * s, y, m2 * s, m3 * s);
        return 1;
    }
    float inner = up.z - (fwd.x + left.y);
    float s = (float)std::sqrt((double)inner + 1.0);
    float z = s * 0.5f;
    s = 0.5f / s;
    float m1 = up.x + fwd.z;
    float m2 = left.z + up.y;
    float m3 = fwd.y - left.x;
    luaSL_pushquaternion(L, m1 * s, m2 * s, z, m3 * s);
    return 1;
}

int ll_rot2fwd(lua_State *L) {
    const float *rq = luaSL_checkquaternion(L, 1);
    RotQuat r{rq[0], rq[1], rq[2], rq[3]};
    // Phlox (LSLSystemAPI.cs 1444-1448): rotate <1,0,0> and normalize. A
    // zero quaternion leaves the vector unrotated, so this answers <1,0,0>.
    RotVec d = rot_vec_normalize(rot_vec_mul_quat(RotVec{1.0f, 0.0f, 0.0f}, r));
    lua_pushvector(L, d.x, d.y, d.z);
    return 1;
}

int ll_rot2left(lua_State *L) {
    const float *rq = luaSL_checkquaternion(L, 1);
    RotQuat r{rq[0], rq[1], rq[2], rq[3]};
    // Phlox (LSLSystemAPI.cs 1450-1454): rotate <0,1,0> and normalize.
    RotVec d = rot_vec_normalize(rot_vec_mul_quat(RotVec{0.0f, 1.0f, 0.0f}, r));
    lua_pushvector(L, d.x, d.y, d.z);
    return 1;
}

int ll_rot2up(lua_State *L) {
    const float *rq = luaSL_checkquaternion(L, 1);
    RotQuat r{rq[0], rq[1], rq[2], rq[3]};
    // Phlox (LSLSystemAPI.cs 1456-1460): rotate <0,0,1> and normalize.
    RotVec d = rot_vec_normalize(rot_vec_mul_quat(RotVec{0.0f, 0.0f, 1.0f}, r));
    lua_pushvector(L, d.x, d.y, d.z);
    return 1;
}

int ll_rotbetween(lua_State *L) {
    const float *av = luaL_checkvector(L, 1);
    RotVec a{av[0], av[1], av[2]};
    const float *bv = luaL_checkvector(L, 2);
    RotVec b{bv[0], bv[1], bv[2]};
    // Phlox (LSLSystemAPI.cs 1462-1472): the dot is a float32 dot widened;
    // the magnitude product is the product of two float32 lengths widened;
    // a zero product and a NaN axis answer Quaternion.Identity. The NaN
    // axis branch is reachable: a cross product that overflows to
    // <inf, 0, 0> passes the 1e-6 guard on the infinite length squared,
    // and the normalize answers <NaN, 0, 0> — inf/inf on the SSE4.1
    // branch, inf * (1/inf) on the scalar one — and the branch answers
    // Identity. The recording's rotbetween_inf_cross pins it on both
    // branches. The angle clamps in double, the axis normalizes in float32
    // and narrows with the C# cast.
    float p1 = a.x * b.x;
    float p2 = a.y * b.y;
    float p3 = a.z * b.z;
    double dot_product = (double)((p1 + p2) + p3);
    float q1 = a.y * b.z;
    float q2 = b.y * a.z;
    float q3 = a.z * b.x;
    float q4 = b.z * a.x;
    float q5 = a.x * b.y;
    float q6 = b.x * a.y;
    RotVec cross{(q1 - q2), (q3 - q4), (q5 - q6)};
    double mag_product = (double)(rot_len(a) * rot_len(b));
    if (mag_product == 0.0) {
        luaSL_pushquaternion(L, 0.0, 0.0, 0.0, 1.0);
        return 1;
    }
    double angle = std::acos(rot_clamp_unit(dot_product / mag_product));
    RotVec axis = rot_vec_normalize(cross);
    if (std::isnan(axis.x)) {
        luaSL_pushquaternion(L, 0.0, 0.0, 0.0, 1.0);
        return 1;
    }
    RotQuat r = rot_create_from_axis_angle(axis, (float)angle);
    luaSL_pushquaternion(L, r.x, r.y, r.z, r.w);
    return 1;
}

int ll_axisangle2rot(lua_State *L) {
    const float *av = luaL_checkvector(L, 1);
    RotVec axis{av[0], av[1], av[2]};
    float angle = (float)luaL_checknumber(L, 2);
    // Phlox (LSLSystemAPI.cs 1474-1478): the axis normalizes (the guard's
    // failure, and a NaN axis, is the zero vector) and CreateFromAxisAngle
    // runs on it. The angle narrows to float32 as the C# parameter does.
    RotQuat r = rot_create_from_axis_angle(rot_vec_normalize(axis), angle);
    luaSL_pushquaternion(L, r.x, r.y, r.z, r.w);
    return 1;
}

void register_rotations(lua_State *L, const char *table) {
    lua_getglobal(L, table);
    if (lua_istable(L, -1)) {
        lua_pushcfunction(L, ll_rot2euler, "Rot2Euler");
        lua_rawsetfield(L, -2, "Rot2Euler");
        lua_pushcfunction(L, ll_euler2rot, "Euler2Rot");
        lua_rawsetfield(L, -2, "Euler2Rot");
        lua_pushcfunction(L, ll_axes2rot, "Axes2Rot");
        lua_rawsetfield(L, -2, "Axes2Rot");
        lua_pushcfunction(L, ll_rot2fwd, "Rot2Fwd");
        lua_rawsetfield(L, -2, "Rot2Fwd");
        lua_pushcfunction(L, ll_rot2left, "Rot2Left");
        lua_rawsetfield(L, -2, "Rot2Left");
        lua_pushcfunction(L, ll_rot2up, "Rot2Up");
        lua_rawsetfield(L, -2, "Rot2Up");
        lua_pushcfunction(L, ll_rotbetween, "RotBetween");
        lua_rawsetfield(L, -2, "RotBetween");
        lua_pushcfunction(L, ll_axisangle2rot, "AxisAngle2Rot");
        lua_rawsetfield(L, -2, "AxisAngle2Rot");
    }
    lua_pop(L, 1);
}

// A script run here sees the memory functions too, so LSL `llGetMemoryLimit`
// and SLua `ll.GetMemoryLimit` work beside `Say`, `GetRegionFPS`,
// `GetRegionTimeDilation`, the F1.1 math family and the F1.4 rotation family.
void populate_say(IEnvironment &environment, lua_State *L) {
    populate_memory(environment, L);
    register_say(L, "ll");
    register_say(L, "llcompat");
    populate_math(environment, L);
    register_rotations(L, "ll");
    register_rotations(L, "llcompat");
}

// Both builtin tables are process-global and their loaders are not
// thread-safe. Tailslide's loader marks itself loaded before it fills the
// symbol table (Tailslide/tailslide/builtins.cc 265-285), so a second script
// thread could compile LSL against a half-filled table. The first LSL compile
// loads it (LSLCompiler.cpp 2312-2318), so one compile runs inside the once.
void init_builtins() {
    static std::once_flag once;
    std::call_once(once, [] {
        luauSL_init_global_builtins(nullptr);
        static const char warm[] = "default{state_entry(){}}";
        size_t warm_len = 0;
        bool warm_error = false;
        FreeBuf warm_asset;
        warm_asset.bytes = luau_lsl_compile_asset(warm, sizeof(warm) - 1, 0, &warm_len, &warm_error);
    });
}

int run_compiled(const char *asset, size_t asset_len, bool is_lsl, float sim_fps, float time_dilation,
                 int32_t *channel, uint8_t *message, size_t message_cap, size_t *message_len, char *err,
                 size_t err_cap) {
    Luau::BytecodeHeader header;
    size_t bytecode_start = 0;
    if (!Luau::readBytecodeHeader(asset, asset_len, header, bytecode_start)) {
        write_cstr(err, err_cap, "asset header did not parse");
        return 1;
    }
    if (header.isLSL != is_lsl || header.apiVersion != 0) {
        write_cstr(err, err_cap, "asset header does not match the environment");
        return 1;
    }

    SayRecord record;
    record.owner = std::this_thread::get_id();
    record.sim_fps = sim_fps;
    record.time_dilation = time_dilation;
    HostCallbacks callbacks;
    callbacks.interruptInstallPolicy = InterruptInstallPolicy::Resident;
    callbacks.populateEnvironment = populate_say;
    auto provisioner = std::make_shared<Provisioner<Script>>(callbacks);
    auto environment = provisioner->createEnvironment(is_lsl, 0);
    if (!environment || environment->getBaseState() == nullptr) {
        write_cstr(err, err_cap, "script environment did not open");
        return 1;
    }

    ImageConfig image_config;
    image_config.asset = asset;
    image_config.assetSize = asset_len;
    image_config.name = "default";
    auto image = provisioner->buildImage(std::move(environment), image_config);
    if (!image || !image->isValid()) {
        const char *why = image ? image->getError().c_str() : "script image did not build";
        if (why == nullptr || why[0] == '\0') {
            why = "script image did not build";
        }
        write_cstr(err, err_cap, why);
        return 1;
    }

    ScriptConfig script_config;
    script_config.hostContext = &record;
    auto script = provisioner->instantiateScript(image, script_config);
    if (!script || !script->loadDefaultState()) {
        write_cstr(err, err_cap, "default state did not load");
        return 1;
    }

    // The staged main is resumed first. LSL's main only registers handlers, so
    // an Ok return still leaves state_entry pending. The harness in
    // CLI/src/Harness.cpp drives that the same way: finish the handler in
    // flight, then call state_entry. The eight-slice cap below and the
    // refusal text are Ferroan's own bound, not the engine's: the harness's
    // resume loop is open-ended (for (;;) at CLI/src/Harness.cpp:98).
    RunResult result;
    for (int slice = 0; slice < 8; slice += 1) {
        int event = Luau::LSLEvent::None;
        if (!script->isHandlerActive()) {
            const bool entry_pending =
                (script->getCurrentEvents() & Luau::LSLEventBit::StateEntry) != 0;
            const bool entry_handled =
                (script->getEventHandlers() & Luau::LSLEventBit::StateEntry) != 0;
            if (entry_pending && entry_handled) {
                event = Luau::LSLEvent::StateEntry;
            } else {
                break;
            }
        }
        RunWindow window(*script, 1.0);
        if (event != Luau::LSLEvent::None) {
            result = script->callEventHandler(event, nullptr);
        } else {
            result = script->resumeEventHandler();
        }
        if (result.status != HandlerRunStatus::Preempted && result.status != HandlerRunStatus::Ok) {
            break;
        }
        if (result.status == HandlerRunStatus::Ok && event == Luau::LSLEvent::StateEntry) {
            break;
        }
    }

    if (result.status == HandlerRunStatus::Fault) {
        const char *fault = script->getFaultString().c_str();
        if (fault == nullptr || fault[0] == '\0') {
            fault = "script faulted";
        }
        write_cstr(err, err_cap, fault);
        return 1;
    }
    if (result.status != HandlerRunStatus::Ok) {
        write_cstr(err, err_cap, "state_entry did not finish");
        return 1;
    }
    if (record.off_thread) {
        write_cstr(err, err_cap, "say ran off the calling thread");
        return 1;
    }
    if (record.bad || !record.have) {
        write_cstr(err, err_cap, "state_entry did not say");
        return 1;
    }
    if (message_len == nullptr || channel == nullptr) {
        write_cstr(err, err_cap, "missing say record");
        return 1;
    }
    *channel = record.channel;
    *message_len = record.message.size();
    if (message == nullptr || record.message.size() > message_cap) {
        write_cstr(err, err_cap, "say record exceeds the buffer");
        return 2;
    }
    if (!record.message.empty()) {
        std::memcpy(message, record.message.data(), record.message.size());
    }
    return 0;
}

namespace {

// The says one drive of a region-start session produced: the drive's
// outbox. The caller takes it after every drive and routes each say once,
// so the outbox is emptied at the start of the next drive. It stops at the
// caps; the run itself is not refused, and `truncated` tells the caller the
// outbox is not the drive's whole set. `trunc_says` and `trunc_bytes` name
// the cap that stopped it, and `trunc_observed` is the observed quantity in
// that cap's unit: the say count that did not fit, or the message bytes
// that did not. The packed form is [int32 channel][uint32 length][bytes],
// little endian, one record per say.
struct StartRecord {
    bool bad = false;
    bool off_thread = false;
    bool truncated = false;
    bool trunc_says = false;
    bool trunc_bytes = false;
    size_t trunc_observed = 0;
    std::thread::id owner;
    // `World.StatsReporter.LastReportedSimFPS` and `World.TimeDilation` as
    // the script thread last stored them, the same pair the default-script
    // run installs.
    float sim_fps = 0.0f;
    float time_dilation = 0.0f;
    int count = 0;
    size_t bytes = 0;
    std::vector<uint8_t> packed;

    // Empty the outbox for the next drive. The caller took the last one.
    void begin_drive() {
        truncated = false;
        trunc_says = false;
        trunc_bytes = false;
        trunc_observed = 0;
        count = 0;
        bytes = 0;
        packed.clear();
    }
};

void put_i32(uint8_t *out, int32_t value) {
    uint32_t wide = static_cast<uint32_t>(value);
    out[0] = static_cast<uint8_t>(wide & 0xff);
    out[1] = static_cast<uint8_t>((wide >> 8) & 0xff);
    out[2] = static_cast<uint8_t>((wide >> 16) & 0xff);
    out[3] = static_cast<uint8_t>((wide >> 24) & 0xff);
}

void put_u32(uint8_t *out, uint32_t value) { put_i32(out, static_cast<int32_t>(value)); }

int ll_start_say(lua_State *L) {
    Script *script = Script::fromLuaState(L);
    if (script == nullptr) {
        return 0;
    }
    auto *record = static_cast<StartRecord *>(script->getHostContext());
    if (record == nullptr || record->bad || record->truncated) {
        return 0;
    }
    if (std::this_thread::get_id() != record->owner) {
        record->off_thread = true;
        record->bad = true;
        return 0;
    }
    int is_integer = 0;
    int channel = lua_tointegerx(L, 1, &is_integer);
    if (is_integer == 0) {
        record->bad = true;
        return 0;
    }
    if (lua_type(L, 2) != LUA_TSTRING) {
        record->bad = true;
        return 0;
    }
    size_t text_len = 0;
    const char *text = lua_tolstring(L, 2, &text_len);
    if (text == nullptr || text_len > FERROAN_EXECUTOR_CHUNK_BYTES) {
        record->bad = true;
        return 0;
    }
    // The cap that stops the outbox is reported in its own unit: the say
    // count for the says cap, the message bytes for the bytes cap.
    if (record->count >= FERROAN_EXECUTOR_START_SAYS) {
        record->truncated = true;
        record->trunc_says = true;
        record->trunc_observed = static_cast<size_t>(record->count) + 1;
        return 0;
    }
    if (record->bytes + text_len > FERROAN_EXECUTOR_START_SAY_BYTES) {
        record->truncated = true;
        record->trunc_bytes = true;
        record->trunc_observed = record->bytes + text_len;
        return 0;
    }
    size_t at = record->packed.size();
    record->packed.resize(at + 8 + text_len);
    put_i32(record->packed.data() + at, channel);
    put_u32(record->packed.data() + at + 4, static_cast<uint32_t>(text_len));
    memcpy(record->packed.data() + at + 8, text, text_len);
    record->count += 1;
    record->bytes += text_len;
    return 0;
}

// The region-start pair reads this run's record, not the default-script one.
float start_region_value(lua_State *L, bool fps) {
    Script *script = Script::fromLuaState(L);
    if (script == nullptr) {
        return 0.0f;
    }
    auto *record = static_cast<StartRecord *>(script->getHostContext());
    if (record == nullptr || std::this_thread::get_id() != record->owner) {
        return 0.0f;
    }
    return fps ? record->sim_fps : record->time_dilation;
}

int ll_start_region_fps(lua_State *L) {
    luaSL_pushfloat(L, start_region_value(L, true));
    return 1;
}

int ll_start_region_time_dilation(lua_State *L) {
    luaSL_pushfloat(L, start_region_value(L, false));
    return 1;
}

// llSleep: the engine hands the sleep to the host (Script.h getSleep: the
// host zeroes it once the sleep is served), and the engine's own harness
// installs the binding this follows (CLI/src/Harness.cpp harness_sleep).
// The pin's scheduler parks the sleeping script on its sleep heap
// (PhloxExecutionScheduler.cs CheckSleepingScripts, 1564); the driver in
// this file parks the session instead of resuming it. A duration the LSL
// type system did not hand over reads as 0.0 and does not park, so the
// binding never faults a script over its argument.
int ll_start_sleep(lua_State *L) {
    Script *script = Script::fromLuaState(L);
    if (script == nullptr) {
        return 0;
    }
    double duration = lua_tonumberx(L, 1, nullptr);
    if (duration > 0.0) {
        script->setSleep(script->getSleep() + static_cast<float>(duration));
    }
    return 0;
}

void register_start_say(lua_State *L, const char *table) {
    lua_getglobal(L, table);
    if (lua_istable(L, -1)) {
        lua_pushcfunction(L, ll_start_say, "Say");
        lua_rawsetfield(L, -2, "Say");
        lua_pushcfunction(L, ll_start_region_fps, "GetRegionFPS");
        lua_rawsetfield(L, -2, "GetRegionFPS");
        lua_pushcfunction(L, ll_start_region_time_dilation, "GetRegionTimeDilation");
        lua_rawsetfield(L, -2, "GetRegionTimeDilation");
        lua_pushcfunction(L, ll_start_sleep, "Sleep");
        lua_rawsetfield(L, -2, "Sleep");
    }
    lua_pop(L, 1);
}

// A region-start script sees the say pair, the sleep binding, the memory
// functions and the region clock pair, the same bindings the default-script
// run installs beside the sleep.
void populate_start(IEnvironment &environment, lua_State *L) {
    populate_memory(environment, L);
    register_start_say(L, "ll");
    register_start_say(L, "llcompat");
    populate_math(environment, L);
    register_rotations(L, "ll");
    register_rotations(L, "llcompat");
}

// `changed(integer)` takes an LSL integer, the same push the memory
// functions use (llsl.cpp 1374-1385).
void push_start_change(lua_State *handler, void *ctx) {
    luaSL_pushnativeinteger(handler, *static_cast<const int32_t *>(ctx));
}

// One held region start. `record` is declared first so it outlives `script`,
// which holds its address through `hostContext` (the same order as
// QuantaSession). The handle keeps the instance the fresh start made, as
// PhloxExecutionScheduler keeps the interpreter in `m_AllScripts` by item id
// (PhloxExecutionScheduler.cs 372): a later event has an instance to reach,
// and a parked or paused script keeps its pending work.
struct RegionSession {
    StartRecord record;
    std::shared_ptr<Provisioner<Script>> provisioner;
    std::shared_ptr<IImage> image;
    std::shared_ptr<Script> script;
    // The `changed()` argument the start posted.
    int32_t change = 0;
    // The default state handles `changed()`: the start posted it.
    bool has_changed = false;
    // The posted `changed` has not run and no state change dropped it.
    // `OnStateChange` clears the pending queue (PhloxExecutionScheduler.cs
    // 3082-3113), so a state change takes the post with it.
    bool changed_owed = false;
    bool ran_state_entry = false;
    bool ran_changed = false;
    // The start sequence ran to its end.
    bool finished = false;
    // The slice cap stopped a drive with work left.
    bool more = false;
    // The event the handler in flight was called for, so a resume's
    // completion is attributed to it.
    // A resume (no new event) keeps it: the handler in flight is still the
    // one the event started, so its completion is still that event's, and
    // a posted `changed` that slept is consumed exactly once.
    int last_event = Luau::LSLEvent::None;
};

// Why a drive stopped.
struct DriveOutcome {
    // The start sequence ran to its end: no pending event, no active
    // handler and no sleep.
    bool finished = false;
    // The seconds the engine holds the script for, when it slept. The host
    // must serve the sleep before the next drive (the pin's sleep heap).
    float sleep = 0.0f;
    // Work is left and the slice cap stopped the drive.
    bool more = false;
};

// The slices one drive runs. A drive is one scheduler pass's work for this
// script; the run queue and the sleep heap own what is left. The script
// thread reports a drive that stops here as the script.region-start-slices
// delay (docs/LIMITS.md).
constexpr int kRegionStartSlices = FERROAN_EXECUTOR_REGION_START_SLICES;

// One slice's window, in the engine's quanta clock seconds. The pin's
// scheduler gives each script SCRIPT_TIMESLICE (8) interpreter ticks a pass
// (PhloxExecutionScheduler.cs 66-68, DoTimeslices); the SLua engine's
// windows are timed instead, so one drive is at most about 20 ms of script
// time and a long start goes back to the run queue rather than holding the
// script thread. The engine adds a punishment sleep to a window that
// overruns three times its quanta (Script.cpp tryYield); 2.5 ms keeps a
// short host stall from reading as an overrun.
constexpr double kRegionStartQuanta = 0.0025;

// Drives the start sequence as far as it goes, following the engine's own
// harness (CLI/src/Harness.cpp run_to_completion) and the pin's scheduler:
// finish whatever is in flight, run a pending state_exit, commit the state
// change with nextState(), run the new state's state_entry, and run the
// posted changed while no state change dropped it. A state without the
// handler drops the event, as the pin's delivery does. A sleep the host has
// not served parks the script instead of being resumed: the pin schedules
// sleeping scripts on its sleep heap (PhloxExecutionScheduler.cs
// CheckSleepingScripts, 1564). Returns 0 when the drive ran, 1 on a fault
// or an engine refusal (text in err).
int drive_region_start(RegionSession &session, DriveOutcome &out, char *err, size_t err_cap) {
    Script *script = session.script.get();
    out.finished = false;
    out.sleep = 0.0f;
    out.more = false;
    for (int slice = 0; slice < kRegionStartSlices; slice += 1) {
        // A sleep the host has not served parks the script: beginRunWindow
        // requires the sleep to have been served, so resuming here would be
        // the host's bug, not the script's.
        if (script->getSleep() > 0.0f) {
            out.sleep = script->getSleep();
            return 0;
        }
        int event = Luau::LSLEvent::None;
        if (!script->isHandlerActive()) {
            // The engine only pends state_exit when the departing state
            // handles it. The commit runs the change into the new state's
            // handlers, with state_entry as the only pending event when the
            // state handles it (Script.h nextState).
            if (script->isStateChangePending() &&
                (script->getCurrentEvents() & Luau::LSLEventBit::StateExit) == 0) {
                script->nextState();
            }
            const uint64_t current = script->getCurrentEvents();
            if ((current & Luau::LSLEventBit::StateExit) != 0) {
                event = Luau::LSLEvent::StateExit;
            } else if ((current & Luau::LSLEventBit::StateEntry) != 0) {
                event = Luau::LSLEvent::StateEntry;
            } else if (session.changed_owed && session.has_changed) {
                event = Luau::LSLEvent::Changed;
            } else {
                out.finished = true;
                return 0;
            }
            if (event != Luau::LSLEvent::Changed) {
                const uint64_t bit = Luau::lslEventBit(event);
                if ((script->getEventHandlers() & bit) == 0) {
                    script->setCurrentEvents(current & ~bit);
                    continue;
                }
            }
        }
        if (event != Luau::LSLEvent::None) {
            session.last_event = event;
        }
        RunWindow window(*script, kRegionStartQuanta);
        RunResult result;
        if (event == Luau::LSLEvent::Changed) {
            result = script->callEventHandler(event, push_start_change, &session.change);
        } else if (event != Luau::LSLEvent::None) {
            result = script->callEventHandler(event, nullptr);
        } else {
            result = script->resumeEventHandler();
        }
        if (result.status == HandlerRunStatus::Fault) {
            const char *fault = script->getFaultString().c_str();
            write_cstr(err, err_cap, (fault == nullptr || fault[0] == '\0') ? "script faulted" : fault);
            return 1;
        }
        if (result.status == HandlerRunStatus::StateChange) {
            // The handler ran to completion and requested the change. The
            // pin's OnStateChange already cleared the queue the start's
            // events were posted to, so the posted changed is gone with it.
            session.changed_owed = false;
        }
        if (result.status == HandlerRunStatus::Ok || result.status == HandlerRunStatus::StateChange) {
            if (session.last_event == Luau::LSLEvent::StateEntry) {
                session.ran_state_entry = true;
            } else if (session.last_event == Luau::LSLEvent::Changed) {
                session.ran_changed = true;
                session.changed_owed = false;
            }
            session.last_event = Luau::LSLEvent::None;
        }
        if (result.status != HandlerRunStatus::Preempted && result.status != HandlerRunStatus::Ok &&
            result.status != HandlerRunStatus::StateChange) {
            write_cstr(err, err_cap, "region start was refused by the engine");
            return 1;
        }
    }
    // The cap stopped the drive. Say whether work is left, and report a
    // sleep the last slice set: the sleep check at the top of each slice
    // would have parked it, but the cap ended the loop first.
    out.sleep = script->getSleep();
    out.more = script->isHandlerActive() || script->isStateChangePending() ||
               (script->getCurrentEvents() &
                   (Luau::LSLEventBit::StateExit | Luau::LSLEventBit::StateEntry)) != 0 ||
               (session.changed_owed && session.has_changed);
    out.finished = !out.more;
    return 0;
}

// Copies the drive's outbox out. The next drive empties it, so every say
// leaves the shim once. Returns 0, or 2 when the packed outbox does not fit
// says_cap (the caps make this unreachable; the check bounds the copy).
int copy_region_record(RegionSession &session, uint8_t *says, size_t says_cap, size_t *says_len,
                       int *truncated, int *trunc_says, int *trunc_bytes, size_t *trunc_observed,
                       char *err, size_t err_cap) {
    StartRecord &record = session.record;
    *says_len = record.packed.size();
    *truncated = record.truncated ? 1 : 0;
    *trunc_says = record.trunc_says ? 1 : 0;
    *trunc_bytes = (record.truncated && !record.trunc_says && record.trunc_bytes) ? 1 : 0;
    *trunc_observed = record.truncated ? record.trunc_observed : 0;
    if (says != nullptr) {
        if (record.packed.size() > says_cap) {
            write_cstr(err, err_cap, "say record exceeds the buffer");
            return 2;
        }
        // An empty outbox (a fault before the first say) has no storage, and
        // memcpy needs valid pointers even for zero bytes; the length and
        // flags above still go out.
        if (!record.packed.empty()) {
            std::memcpy(says, record.packed.data(), record.packed.size());
        }
    }
    return 0;
}

// Copies a faulted drive's outbox out beside the fault, so the says the
// script made before it are delivered once, in order, and then the fault.
// A record the say callback flagged (off the thread, or not valid) is not
// copied; neither is one that does not fit (unreachable under the caps).
// The fault text in err is left as the drive wrote it.
void copy_faulted_record(RegionSession &session, uint8_t *says, size_t says_cap, size_t *says_len,
                         int *truncated, int *trunc_says, int *trunc_bytes, size_t *trunc_observed) {
    if (session.record.off_thread || session.record.bad) {
        return;
    }
    char ignored[1];
    if (copy_region_record(session, says, says_cap, says_len, truncated, trunc_says, trunc_bytes,
                           trunc_observed, ignored, sizeof ignored) != 0) {
        *says_len = 0;
        *truncated = 0;
        *trunc_says = 0;
        *trunc_bytes = 0;
        *trunc_observed = 0;
    }
}

} // namespace

extern "C" FerroanRegion *ferroan_executor_region_open(const uint8_t *source, size_t len, int32_t change,
                                                       int run, float sim_fps, float time_dilation,
                                                       uint8_t *says, size_t says_cap, size_t *says_len,
                                                       int *truncated, int *trunc_says, int *trunc_bytes,
                                                       size_t *trunc_observed, int *queued_state_entry,
                                                       int *queued_changed, int *ran_state_entry,
                                                       int *ran_changed, float *sleep, int *finished,
                                                       char *err, size_t err_cap) {
    if (says_len == nullptr || truncated == nullptr || trunc_says == nullptr || trunc_bytes == nullptr ||
        trunc_observed == nullptr || queued_state_entry == nullptr || queued_changed == nullptr ||
        ran_state_entry == nullptr || ran_changed == nullptr || sleep == nullptr || finished == nullptr) {
        write_cstr(err, err_cap, "missing start record");
        return nullptr;
    }
    *says_len = 0;
    *truncated = 0;
    *trunc_says = 0;
    *trunc_bytes = 0;
    *trunc_observed = 0;
    *queued_state_entry = 0;
    *queued_changed = 0;
    *ran_state_entry = 0;
    *ran_changed = 0;
    *sleep = 0.0f;
    *finished = 0;
    if (source == nullptr && len != 0) {
        write_cstr(err, err_cap, "missing source");
        return nullptr;
    }
    if (len > FERROAN_EXECUTOR_CHUNK_BYTES) {
        write_cstr(err, err_cap, "source exceeds the byte cap");
        return nullptr;
    }
    if (run != 0 && run != 1) {
        write_cstr(err, err_cap, "unknown run flag");
        return nullptr;
    }
    auto *session = new RegionSession();
    try {
        init_builtins();
        const char *text = source == nullptr ? "" : reinterpret_cast<const char *>(source);
        size_t out_len = 0;
        bool is_error = false;
        FreeBuf asset;
        asset.bytes = luau_lsl_compile_asset(text, len, 0, &out_len, &is_error);
        if (asset.bytes == nullptr || is_error) {
            write_err(err, err_cap, asset.bytes, out_len);
            delete session;
            return nullptr;
        }
        session->record.owner = std::this_thread::get_id();
        session->record.sim_fps = sim_fps;
        session->record.time_dilation = time_dilation;
        session->change = change;
        HostCallbacks callbacks;
        callbacks.interruptInstallPolicy = InterruptInstallPolicy::Resident;
        callbacks.populateEnvironment = populate_start;
        session->provisioner = std::make_shared<Provisioner<Script>>(callbacks);
        auto environment = session->provisioner->createEnvironment(true, 0);
        if (!environment || environment->getBaseState() == nullptr) {
            write_cstr(err, err_cap, "script environment did not open");
            delete session;
            return nullptr;
        }
        ImageConfig image_config;
        image_config.asset = asset.bytes;
        image_config.assetSize = out_len;
        image_config.name = "region-start";
        session->image = session->provisioner->buildImage(std::move(environment), image_config);
        if (!session->image || !session->image->isValid()) {
            const char *why = session->image ? session->image->getError().c_str() : "script image did not build";
            if (why == nullptr || why[0] == '\0') {
                why = "script image did not build";
            }
            write_cstr(err, err_cap, why);
            delete session;
            return nullptr;
        }
        ScriptConfig script_config;
        script_config.hostContext = &session->record;
        session->script = session->provisioner->instantiateScript(session->image, script_config);
        if (!session->script || !session->script->loadDefaultState()) {
            write_cstr(err, err_cap, "default state did not load");
            delete session;
            return nullptr;
        }
        // The default state's handler set is known here: LSL takes it off
        // the asset header (Script.cpp loadDefaultState). The start posts
        // state_entry always, and changed only when the state handles it,
        // as the pin's scheduler posts them.
        session->has_changed =
            (session->script->getEventHandlers() & Luau::LSLEventBit::Changed) != 0;
        session->changed_owed = session->has_changed;
        *queued_state_entry = 1;
        *queued_changed = session->has_changed ? 1 : 0;
        if (run != 0) {
            DriveOutcome out;
            session->record.begin_drive();
            if (drive_region_start(*session, out, err, err_cap) != 0) {
                // The says the drive made before the fault leave the shim
                // with it, as the pin's llSay has already published them
                // (LSLSystemAPI.cs 1542). The fault text stays in err.
                copy_faulted_record(*session, says, says_cap, says_len, truncated, trunc_says,
                                    trunc_bytes, trunc_observed);
                delete session;
                return nullptr;
            }
            session->finished = out.finished;
            session->more = out.more;
            if (session->record.off_thread) {
                write_cstr(err, err_cap, "say ran off the calling thread");
                delete session;
                return nullptr;
            }
            if (session->record.bad) {
                write_cstr(err, err_cap, "say record is not valid");
                delete session;
                return nullptr;
            }
            *sleep = out.sleep;
            *finished = out.finished ? 1 : 0;
        }
        *ran_state_entry = session->ran_state_entry ? 1 : 0;
        *ran_changed = session->ran_changed ? 1 : 0;
        if (copy_region_record(*session, says, says_cap, says_len, truncated, trunc_says, trunc_bytes,
                               trunc_observed, err, err_cap) != 0) {
            delete session;
            return nullptr;
        }
        return reinterpret_cast<FerroanRegion *>(session);
    } catch (const std::exception &ex) {
        write_cstr(err, err_cap, ex.what());
        delete session;
        return nullptr;
    } catch (...) {
        write_cstr(err, err_cap, "region start failed");
        delete session;
        return nullptr;
    }
}

extern "C" int ferroan_executor_region_continue(FerroanRegion *handle, float sim_fps, float time_dilation,
                                                uint8_t *says, size_t says_cap, size_t *says_len,
                                                int *truncated, int *trunc_says, int *trunc_bytes,
                                                size_t *trunc_observed, int *queued_state_entry,
                                                int *queued_changed, int *ran_state_entry,
                                                int *ran_changed, float *sleep, int *finished,
                                                char *err, size_t err_cap) {
    if (handle == nullptr || says_len == nullptr || truncated == nullptr || trunc_says == nullptr ||
        trunc_bytes == nullptr || trunc_observed == nullptr || queued_state_entry == nullptr ||
        queued_changed == nullptr || ran_state_entry == nullptr || ran_changed == nullptr ||
        sleep == nullptr || finished == nullptr) {
        write_cstr(err, err_cap, "missing start record");
        return 1;
    }
    *says_len = 0;
    *truncated = 0;
    *trunc_says = 0;
    *trunc_bytes = 0;
    *trunc_observed = 0;
    *queued_state_entry = 0;
    *queued_changed = 0;
    *ran_state_entry = 0;
    *ran_changed = 0;
    *sleep = 0.0f;
    *finished = 0;
    auto *session = reinterpret_cast<RegionSession *>(handle);
    try {
        // The scheduler served the sleep: clear it before the window, the
        // same shape as the pin's resume (Script.h getSleep: the host
        // zeroes it once the sleep is served). A finished script's drive is
        // a no-op that reports finished.
        session->script->setSleep(0.0f);
        session->record.sim_fps = sim_fps;
        session->record.time_dilation = time_dilation;
        session->record.begin_drive();
        DriveOutcome out;
        int code = drive_region_start(*session, out, err, err_cap);
        session->finished = out.finished;
        session->more = out.more;
        if (code != 0) {
            // The says the drive made before the fault leave the shim with
            // it, as the pin's llSay has already published them
            // (LSLSystemAPI.cs 1542). The fault text stays in err.
            copy_faulted_record(*session, says, says_cap, says_len, truncated, trunc_says,
                                trunc_bytes, trunc_observed);
            return code;
        }
        if (session->record.off_thread) {
            write_cstr(err, err_cap, "say ran off the calling thread");
            return 1;
        }
        if (session->record.bad) {
            write_cstr(err, err_cap, "say record is not valid");
            return 1;
        }
        *queued_state_entry = 1;
        *queued_changed = session->has_changed ? 1 : 0;
        *ran_state_entry = session->ran_state_entry ? 1 : 0;
        *ran_changed = session->ran_changed ? 1 : 0;
        *sleep = out.sleep;
        *finished = out.finished ? 1 : 0;
        return copy_region_record(*session, says, says_cap, says_len, truncated, trunc_says,
                                  trunc_bytes, trunc_observed, err, err_cap);
    } catch (const std::exception &ex) {
        write_cstr(err, err_cap, ex.what());
        return 1;
    } catch (...) {
        write_cstr(err, err_cap, "region start failed");
        return 1;
    }
}

extern "C" void ferroan_executor_region_close(FerroanRegion *handle) {
    if (handle == nullptr) {
        return;
    }
    delete reinterpret_cast<RegionSession *>(handle);
}

double still_clock() { return 0.0; }

// Pin9 declares the four memory functions as LSL integers (LSLSystemAPI.cs
// 3134-3142). `lua_pushinteger` pushes a double (lapi.cpp 748-753), which an
// LSL `==` against an integer literal does not match. `luaSL_pushnativeinteger`
// pushes the LSL integer on an LSL VM and a number otherwise (llsl.cpp
// 1374-1385).
int push_memory_int(lua_State *L, int value) {
    return luaSL_pushnativeinteger(L, value);
}

int ll_get_memory_limit(lua_State *L) {
    return push_memory_int(L, kDefaultMemoryLimit);
}

struct MemorySample {
    int at_free_limit = -1;
    int at_free_used = -1;
    int at_used = -1;
};

thread_local MemorySample memory_sample;

int ll_get_used_memory(lua_State *L) {
    Script *script = Script::fromLuaState(L);
    int used = script == nullptr ? 0 : script->getUsedMemory();
    memory_sample.at_used = used;
    return push_memory_int(L, used);
}

int ll_get_free_memory(lua_State *L) {
    Script *script = Script::fromLuaState(L);
    int limit = 0;
    int used = 0;
    if (script != nullptr) {
        limit = script->getMemoryLimit();
        used = script->getUsedMemory();
    }
    memory_sample.at_free_limit = limit;
    memory_sample.at_free_used = used;
    return push_memory_int(L, limit - used);
}

int ll_set_memory_limit(lua_State *L) {
    Script *script = Script::fromLuaState(L);
    int is_integer = 0;
    int limit = lua_tointegerx(L, 1, &is_integer);
    // Pin9 returns 1 for 131072 on any state, including ordinary evaluation
    // of the base state, which has no script instance (LSLSystemAPI.cs
    // 3136-3142). The instance is updated only when one is present.
    int result = 0;
    if (is_integer != 0 && limit == kDefaultMemoryLimit) {
        if (script != nullptr) {
            script->setMemoryLimit(limit);
        }
        result = 1;
    }
    return push_memory_int(L, result);
}

void register_memory(lua_State *L, const char *table) {
    lua_getglobal(L, table);
    if (lua_istable(L, -1)) {
        lua_pushcfunction(L, ll_get_memory_limit, "GetMemoryLimit");
        lua_rawsetfield(L, -2, "GetMemoryLimit");
        lua_pushcfunction(L, ll_set_memory_limit, "SetMemoryLimit");
        lua_rawsetfield(L, -2, "SetMemoryLimit");
        lua_pushcfunction(L, ll_get_free_memory, "GetFreeMemory");
        lua_rawsetfield(L, -2, "GetFreeMemory");
        lua_pushcfunction(L, ll_get_used_memory, "GetUsedMemory");
        lua_rawsetfield(L, -2, "GetUsedMemory");
    }
    lua_pop(L, 1);
}

void populate_memory(IEnvironment &, lua_State *L) {
    register_memory(L, "ll");
    register_memory(L, "llcompat");
}

void reset_memory_sample() {
    memory_sample = MemorySample{};
}

// 0 finished, 1 fault (text in fault), 2 did not finish.
int drive_script(Script &script, char *fault, size_t fault_cap) {
    RunResult result;
    for (int slice = 0; slice < 8; slice += 1) {
        if (slice > 0 && !script.isHandlerActive()) {
            break;
        }
        RunWindow window(script, 1.0);
        result = script.resumeEventHandler();
        if (result.status != HandlerRunStatus::Preempted) {
            break;
        }
    }
    if (result.status == HandlerRunStatus::Fault) {
        const char *text = script.getFaultString().c_str();
        if (text == nullptr || text[0] == '\0') {
            text = "script faulted";
        }
        write_cstr(fault, fault_cap, text);
        return 1;
    }
    if (result.status != HandlerRunStatus::Ok) {
        return 2;
    }
    return 0;
}

int finish_handler(Script &script, char *err, size_t err_cap, bool event, int event_index) {
    RunResult result;
    if (event) {
        RunWindow window(script, 1.0);
        result = script.callEventHandler(event_index, nullptr);
    } else {
        for (int slice = 0; slice < 8; slice += 1) {
            if (slice > 0 && !script.isHandlerActive()) {
                break;
            }
            RunWindow window(script, 1.0);
            result = script.resumeEventHandler();
            if (result.status != HandlerRunStatus::Preempted) {
                break;
            }
        }
    }
    if (result.status == HandlerRunStatus::Fault) {
        const char *fault = script.getFaultString().c_str();
        if (fault == nullptr || fault[0] == '\0') {
            fault = "script faulted";
        }
        write_cstr(err, err_cap, fault);
        return 1;
    }
    if (result.status != HandlerRunStatus::Ok) {
        write_cstr(err, err_cap, "script did not finish");
        return 1;
    }
    return 0;
}

bool read_global(Script &script, const char *name, int *out) {
    lua_State *L = script.getInstanceState();
    if (L == nullptr || out == nullptr) {
        return false;
    }
    lua_getglobal(L, name);
    int is_integer = 0;
    int value = lua_tointegerx(L, -1, &is_integer);
    lua_pop(L, 1);
    if (is_integer == 0) {
        return false;
    }
    *out = value;
    return true;
}

struct Image {
    std::shared_ptr<Provisioner<Script>> provisioner;
    std::shared_ptr<Luau::Executor::IImage> image;
};

int compile_luau(const uint8_t *source, size_t len, std::string &asset, char *err, size_t err_cap) {
    if (source == nullptr && len != 0) {
        write_cstr(err, err_cap, "missing source");
        return 1;
    }
    if (len > FERROAN_EXECUTOR_CHUNK_BYTES) {
        write_cstr(err, err_cap, "source exceeds the byte cap");
        return 1;
    }
    init_builtins();
    const char *text = source == nullptr ? "" : reinterpret_cast<const char *>(source);
    asset = Luau::compileAssetOrThrow(std::string(text, len), 0);
    Luau::BytecodeHeader header;
    size_t bytecode_start = 0;
    if (!Luau::readBytecodeHeader(asset.data(), asset.size(), header, bytecode_start) || header.isLSL ||
        header.apiVersion != 0) {
        write_cstr(err, err_cap, "asset header does not match the environment");
        return 1;
    }
    return 0;
}

int open_image(const std::string &asset, Image &out, char *err, size_t err_cap) {
    HostCallbacks callbacks;
    callbacks.interruptInstallPolicy = InterruptInstallPolicy::Resident;
    callbacks.quantaClockProvider = still_clock;
    callbacks.populateEnvironment = populate_memory;
    auto provisioner = std::make_shared<Provisioner<Script>>(callbacks);
    auto environment = provisioner->createEnvironment(false, 0);
    if (!environment || environment->getBaseState() == nullptr) {
        write_cstr(err, err_cap, "script environment did not open");
        return 1;
    }
    ImageConfig image_config;
    image_config.asset = asset.data();
    image_config.assetSize = asset.size();
    image_config.name = "memory";
    auto image = provisioner->buildImage(std::move(environment), image_config);
    if (!image || !image->isValid()) {
        const char *why = image ? image->getError().c_str() : "script image did not build";
        if (why == nullptr || why[0] == '\0') {
            why = "script image did not build";
        }
        write_cstr(err, err_cap, why);
        return 1;
    }
    out.provisioner = std::move(provisioner);
    out.image = std::move(image);
    return 0;
}

std::shared_ptr<Script> start_script(Image &image, char *err, size_t err_cap) {
    ScriptConfig script_config;
    auto script = image.provisioner->instantiateScript(image.image, script_config);
    if (!script || !script->loadDefaultState()) {
        write_cstr(err, err_cap, "default state did not load");
        return nullptr;
    }
    if (finish_handler(*script, err, err_cap, false, 0) != 0) {
        return nullptr;
    }
    return script;
}

} // namespace

extern "C" int ferroan_executor_run_script(const uint8_t *source, size_t len, int is_lsl, float sim_fps,
                                           float time_dilation, int32_t *channel, uint8_t *message,
                                           size_t message_cap, size_t *message_len, char *err, size_t err_cap) {
    if (channel == nullptr || message_len == nullptr) {
        write_cstr(err, err_cap, "missing say record");
        return 1;
    }
    if (source == nullptr && len != 0) {
        write_cstr(err, err_cap, "missing source");
        return 1;
    }
    if (len > FERROAN_EXECUTOR_CHUNK_BYTES) {
        write_cstr(err, err_cap, "source exceeds the byte cap");
        return 1;
    }
    if (is_lsl != 0 && is_lsl != 1) {
        write_cstr(err, err_cap, "unknown script kind");
        return 1;
    }
    try {
        init_builtins();
        const char *text = source == nullptr ? "" : reinterpret_cast<const char *>(source);
        if (is_lsl == 1) {
            size_t out_len = 0;
            bool is_error = false;
            FreeBuf asset;
            asset.bytes = luau_lsl_compile_asset(text, len, 0, &out_len, &is_error);
            if (asset.bytes == nullptr || is_error) {
                write_err(err, err_cap, asset.bytes, out_len);
                return 1;
            }
            return run_compiled(asset.bytes, out_len, true, sim_fps, time_dilation, channel, message, message_cap,
                                message_len, err, err_cap);
        }
        std::string asset = Luau::compileAssetOrThrow(std::string(text, len), 0);
        return run_compiled(asset.data(), asset.size(), false, sim_fps, time_dilation, channel, message,
                            message_cap, message_len, err, err_cap);
    } catch (const std::exception &ex) {
        write_cstr(err, err_cap, ex.what());
        return 1;
    } catch (...) {
        write_cstr(err, err_cap, "script failed");
        return 1;
    }
}

extern "C" int ferroan_executor_memory_grow(const uint8_t *source, size_t len, int *grew, int *kept, int *used,
                                            int *limit, char *err, size_t err_cap) {
    if (grew == nullptr || kept == nullptr || used == nullptr || limit == nullptr) {
        write_cstr(err, err_cap, "missing memory record");
        return 1;
    }
    try {
        std::string asset;
        if (compile_luau(source, len, asset, err, err_cap) != 0) {
            return 1;
        }
        Image image;
        if (open_image(asset, image, err, err_cap) != 0) {
            return 1;
        }
        auto script = start_script(image, err, err_cap);
        if (!script) {
            return 1;
        }
        if (!read_global(*script, "grew", grew) || !read_global(*script, "kept", kept)) {
            write_cstr(err, err_cap, "memory globals are missing");
            return 1;
        }
        *used = script->getUsedMemory();
        *limit = script->getMemoryLimit();
        return 0;
    } catch (const std::exception &ex) {
        write_cstr(err, err_cap, ex.what());
        return 1;
    } catch (...) {
        write_cstr(err, err_cap, "script failed");
        return 1;
    }
}

extern "C" int ferroan_executor_memory_host(const uint8_t *source, size_t len, int *limit, int *same, int *other,
                                            int *free_mem, int *used, int *vm_limit, int *vm_used, int *at_free_used,
                                            char *err, size_t err_cap) {
    if (limit == nullptr || same == nullptr || other == nullptr || free_mem == nullptr || used == nullptr ||
        vm_limit == nullptr || vm_used == nullptr || at_free_used == nullptr) {
        write_cstr(err, err_cap, "missing memory record");
        return 1;
    }
    try {
        reset_memory_sample();
        std::string asset;
        if (compile_luau(source, len, asset, err, err_cap) != 0) {
            return 1;
        }
        Image image;
        if (open_image(asset, image, err, err_cap) != 0) {
            return 1;
        }
        auto script = start_script(image, err, err_cap);
        if (!script) {
            return 1;
        }
        if (!read_global(*script, "limit", limit) || !read_global(*script, "same", same) ||
            !read_global(*script, "other", other) || !read_global(*script, "free", free_mem) ||
            !read_global(*script, "used", used)) {
            write_cstr(err, err_cap, "memory globals are missing");
            return 1;
        }
        *vm_limit = script->getMemoryLimit();
        *vm_used = memory_sample.at_used;
        if (at_free_used != nullptr) {
            *at_free_used = memory_sample.at_free_used;
        }
        return 0;
    } catch (const std::exception &ex) {
        write_cstr(err, err_cap, ex.what());
        return 1;
    } catch (...) {
        write_cstr(err, err_cap, "script failed");
        return 1;
    }
}

extern "C" int ferroan_executor_memory_pair(const uint8_t *source, size_t len, int *first_base, int *second_base,
                                            int *first_after, int *second_after, int *first_reading,
                                            int *second_reading, char *err, size_t err_cap) {
    if (first_base == nullptr || second_base == nullptr || first_after == nullptr || second_after == nullptr ||
        first_reading == nullptr || second_reading == nullptr) {
        write_cstr(err, err_cap, "missing memory record");
        return 1;
    }
    try {
        std::string asset;
        if (compile_luau(source, len, asset, err, err_cap) != 0) {
            return 1;
        }
        Image image;
        if (open_image(asset, image, err, err_cap) != 0) {
            return 1;
        }
        auto first = start_script(image, err, err_cap);
        auto second = start_script(image, err, err_cap);
        if (!first || !second) {
            return 1;
        }
        *first_base = first->getUsedMemory();
        *second_base = second->getUsedMemory();
        if (finish_handler(*first, err, err_cap, true, Luau::LSLEvent::MovingStart) != 0) {
            return 1;
        }
        *first_after = first->getUsedMemory();
        if (finish_handler(*second, err, err_cap, true, Luau::LSLEvent::MovingEnd) != 0) {
            return 1;
        }
        *second_after = second->getUsedMemory();
        if (!read_global(*first, "reading", first_reading) || !read_global(*second, "reading", second_reading)) {
            write_cstr(err, err_cap, "memory globals are missing");
            return 1;
        }
        return 0;
    } catch (const std::exception &ex) {
        write_cstr(err, err_cap, ex.what());
        return 1;
    } catch (...) {
        write_cstr(err, err_cap, "script failed");
        return 1;
    }
}

extern "C" int ferroan_executor_memory_fault(const uint8_t *source, size_t len, int *seen, char *fault,
                                             size_t fault_cap, char *err, size_t err_cap) {
    if (seen == nullptr) {
        write_cstr(err, err_cap, "missing memory record");
        return 1;
    }
    try {
        std::string asset;
        if (compile_luau(source, len, asset, err, err_cap) != 0) {
            return 1;
        }
        Image image;
        if (open_image(asset, image, err, err_cap) != 0) {
            return 1;
        }
        ScriptConfig script_config;
        auto script = image.provisioner->instantiateScript(image.image, script_config);
        if (!script || !script->loadDefaultState()) {
            write_cstr(err, err_cap, "default state did not load");
            return 1;
        }
        int drove = drive_script(*script, fault, fault_cap);
        if (drove != 1) {
            write_cstr(err, err_cap, drove == 0 ? "script did not fault" : "script did not finish");
            return 1;
        }
        if (!read_global(*script, "seen", seen)) {
            *seen = -1;
        }
        return 0;
    } catch (const std::exception &ex) {
        write_cstr(err, err_cap, ex.what());
        return 1;
    } catch (...) {
        write_cstr(err, err_cap, "script failed");
        return 1;
    }
}

namespace {

// Last installed clock wins for the duration of one call. The mutex keeps a
// second call from stepping the same clock. This is not a watchdog thread.
struct StepClock {
    double clock = 0.0;
    double step = 0.0;
    static StepClock *current;

    static double read() {
        if (current == nullptr) {
            return 0.0;
        }
        current->clock += current->step;
        return current->clock;
    }
};

StepClock *StepClock::current = nullptr;

struct ClockUse {
    StepClock *previous = nullptr;
    StepClock clock;

    explicit ClockUse(double step) : previous(StepClock::current) {
        clock.step = step;
        StepClock::current = &clock;
    }

    ~ClockUse() { StepClock::current = previous; }

    ClockUse(const ClockUse &) = delete;
    ClockUse &operator=(const ClockUse &) = delete;
};

struct PrintRecord {
    std::string text;
    bool bad = false;
};

int capture_print(lua_State *L) {
    Script *script = Script::fromLuaState(L);
    if (script == nullptr) {
        return 0;
    }
    auto *record = static_cast<PrintRecord *>(script->getHostContext());
    if (record == nullptr || record->bad) {
        return 0;
    }
    if (lua_type(L, 1) != LUA_TSTRING) {
        record->bad = true;
        return 0;
    }
    size_t text_len = 0;
    const char *text = lua_tolstring(L, 1, &text_len);
    if (text == nullptr) {
        record->bad = true;
        return 0;
    }
    size_t extra = record->text.empty() ? 0 : 1;
    if (text_len > FERROAN_EXECUTOR_CHUNK_BYTES || record->text.size() + extra + text_len > 4096) {
        record->bad = true;
        return 0;
    }
    if (extra != 0) {
        record->text.push_back('\n');
    }
    record->text.append(text, text_len);
    return 0;
}

// A quanta script sees the memory functions, the F1.1 math family and the
// F1.4 rotation family too, the same bindings the default-script run
// installs, so a scheduled script and a default script resolve `ll.Log`,
// `ll.Rot2Euler` and their eleven and seven siblings the same way (Q335,
// Q338). Both quanta entry points, `run_quanta` and the
// `begin_script`/`resume_script` pair, build their environment here. The Say
// replacement is not installed here: the quanta host context is the print
// record, not the say record `ll.Say` reads.
void populate_print(IEnvironment &environment, lua_State *L) {
    populate_memory(environment, L);
    populate_math(environment, L);
    register_rotations(L, "ll");
    register_rotations(L, "llcompat");
    lua_pushcfunction(L, capture_print, "capture_print");
    lua_setglobal(L, "print");
}

std::mutex &quanta_mutex() {
    static std::mutex mu;
    return mu;
}

// One live script. The clock accumulates across resumes of this script only.
// `record` is declared first so it outlives `script`, which holds its address.
struct QuantaSession {
    PrintRecord record;
    StepClock clock;
    double quanta = 0.0;
    int status = 0;
    bool ran = false;
    std::shared_ptr<Provisioner<Script>> provisioner;
    std::shared_ptr<IImage> image;
    std::shared_ptr<Script> script;
};

int copy_session_print(const QuantaSession *session, uint8_t *printed, size_t printed_cap, size_t *printed_len,
                       char *err, size_t err_cap) {
    if (session->record.bad) {
        write_cstr(err, err_cap, "print record is not a string");
        return 1;
    }
    *printed_len = session->record.text.size();
    if (printed == nullptr || session->record.text.size() > printed_cap) {
        write_cstr(err, err_cap, "print record exceeds the buffer");
        return 1;
    }
    if (!session->record.text.empty()) {
        std::memcpy(printed, session->record.text.data(), session->record.text.size());
    }
    return 0;
}

void session_flags(const QuantaSession *session, int *yield_due, int *handler_active, float *sleep_after) {
    if (yield_due != nullptr) {
        *yield_due = session->script->isYieldDue() ? 1 : 0;
    }
    if (handler_active != nullptr) {
        *handler_active = session->script->isHandlerActive() ? 1 : 0;
    }
    if (sleep_after != nullptr) {
        *sleep_after = session->script->getSleep();
    }
}

int step_session(QuantaSession *session, bool clear_sleep, char *err, size_t err_cap) {
    if (session->ran && session->status == static_cast<int>(HandlerRunStatus::Ok)) {
        write_cstr(err, err_cap, "script has finished");
        return 3;
    }
    if (clear_sleep) {
        session->script->setSleep(0.0f);
    }
    StepClock *previous = StepClock::current;
    StepClock::current = &session->clock;
    RunResult result;
    {
        RunWindow window(*session->script, session->quanta);
        result = session->script->resumeEventHandler();
    }
    StepClock::current = previous;
    session->ran = true;
    session->status = static_cast<int>(result.status);
    if (result.status == HandlerRunStatus::Fault) {
        const char *fault = session->script->getFaultString().c_str();
        if (fault == nullptr || fault[0] == '\0') {
            fault = "script faulted";
        }
        write_cstr(err, err_cap, fault);
        return 1;
    }
    return 0;
}

} // namespace

extern "C" int ferroan_executor_run_quanta(const uint8_t *source, size_t len, double clock_step, double quanta,
                                           int max_resumes, int *first_status, int *yield_due, int *handler_active,
                                           int *preemptions, int *resumes, float *sleep_after, uint8_t *printed,
                                           size_t printed_cap, size_t *printed_len, char *err, size_t err_cap) {
    if (resumes != nullptr) {
        *resumes = 0;
    }
    if (first_status == nullptr || yield_due == nullptr || handler_active == nullptr || preemptions == nullptr ||
        resumes == nullptr || sleep_after == nullptr || printed_len == nullptr) {
        write_cstr(err, err_cap, "missing quanta record");
        return 1;
    }
    if (source == nullptr && len != 0) {
        write_cstr(err, err_cap, "missing source");
        return 1;
    }
    if (len > FERROAN_EXECUTOR_CHUNK_BYTES) {
        write_cstr(err, err_cap, "source exceeds the byte cap");
        return 1;
    }
    if (!std::isfinite(clock_step) || !std::isfinite(quanta) || clock_step < 0.0 || quanta <= 0.0) {
        write_cstr(err, err_cap, "clock is not finite");
        return 1;
    }
    if (max_resumes < 1) {
        write_cstr(err, err_cap, "quanta resume did not finish");
        return 2;
    }

    std::lock_guard<std::mutex> guard(quanta_mutex());
    ClockUse clock(clock_step);

    try {
        init_builtins();
        const char *text = source == nullptr ? "" : reinterpret_cast<const char *>(source);
        std::string asset = Luau::compileAssetOrThrow(std::string(text, len), 0);
        Luau::BytecodeHeader header;
        size_t bytecode_start = 0;
        if (!Luau::readBytecodeHeader(asset.data(), asset.size(), header, bytecode_start)) {
            write_cstr(err, err_cap, "asset header did not parse");
            return 1;
        }
        if (header.isLSL || header.apiVersion != 0) {
            write_cstr(err, err_cap, "asset header does not match the environment");
            return 1;
        }

        PrintRecord record;
        HostCallbacks callbacks;
        callbacks.interruptInstallPolicy = InterruptInstallPolicy::Resident;
        callbacks.quantaClockProvider = StepClock::read;
        callbacks.populateEnvironment = populate_print;
        auto provisioner = std::make_shared<Provisioner<Script>>(callbacks);
        auto environment = provisioner->createEnvironment(false, 0);
        if (!environment || environment->getBaseState() == nullptr) {
            write_cstr(err, err_cap, "script environment did not open");
            return 1;
        }

        ImageConfig image_config;
        image_config.asset = asset.data();
        image_config.assetSize = asset.size();
        image_config.name = "quanta";
        auto image = provisioner->buildImage(std::move(environment), image_config);
        if (!image || !image->isValid()) {
            const char *why = image ? image->getError().c_str() : "script image did not build";
            if (why == nullptr || why[0] == '\0') {
                why = "script image did not build";
            }
            write_cstr(err, err_cap, why);
            return 1;
        }

        ScriptConfig script_config;
        script_config.hostContext = &record;
        auto script = provisioner->instantiateScript(image, script_config);
        if (!script || !script->loadDefaultState()) {
            write_cstr(err, err_cap, "default state did not load");
            return 1;
        }

        // The first resume is the staged main. Later resumes zero the sleep
        // before the window, which is the pin's resumeToCompletion shape.
        // Neither call is lua_gc or luaSL_may_interrupt.
        int taken = 0;
        auto step = [&](RunResult &result) -> int {
            if (taken >= max_resumes) {
                *resumes = taken;
                write_cstr(err, err_cap, "quanta resume did not finish");
                return 2;
            }
            RunWindow window(*script, quanta);
            result = script->resumeEventHandler();
            taken += 1;
            *resumes = taken;
            return 0;
        };

        RunResult first;
        if (int capped = step(first)) {
            return capped;
        }
        *first_status = static_cast<int>(first.status);
        *yield_due = script->isYieldDue() ? 1 : 0;
        *handler_active = script->isHandlerActive() ? 1 : 0;

        int preempts = 0;
        RunResult result = first;
        while (result.status == HandlerRunStatus::Preempted) {
            script->setSleep(0.0f);
            if (int capped = step(result)) {
                *preemptions = preempts;
                return capped;
            }
            if (result.status == HandlerRunStatus::Preempted) {
                preempts += 1;
            }
        }
        *preemptions = preempts;
        if (result.status == HandlerRunStatus::Fault) {
            const char *fault = script->getFaultString().c_str();
            if (fault == nullptr || fault[0] == '\0') {
                fault = "script faulted";
            }
            write_cstr(err, err_cap, fault);
            return 1;
        }
        if (result.status != HandlerRunStatus::Ok) {
            write_cstr(err, err_cap, "script did not finish");
            return 1;
        }
        if (record.bad) {
            write_cstr(err, err_cap, "print record is not a string");
            return 1;
        }
        *sleep_after = script->getSleep();
        *printed_len = record.text.size();
        if (printed == nullptr || record.text.size() > printed_cap) {
            write_cstr(err, err_cap, "print record exceeds the buffer");
            return 1;
        }
        if (!record.text.empty()) {
            std::memcpy(printed, record.text.data(), record.text.size());
        }
        return 0;
    } catch (const std::exception &ex) {
        write_cstr(err, err_cap, ex.what());
        return 1;
    } catch (...) {
        write_cstr(err, err_cap, "script failed");
        return 1;
    }
}

extern "C" FerroanQuanta *ferroan_executor_quanta_open(const uint8_t *source, size_t len, double clock_step,
                                                       double quanta, int *status, int *yield_due, int *handler_active,
                                                       float *sleep_after, uint8_t *printed, size_t printed_cap,
                                                       size_t *printed_len, char *err, size_t err_cap) {
    if (status != nullptr) {
        *status = 0;
    }
    if (printed_len != nullptr) {
        *printed_len = 0;
    }
    if (status == nullptr || yield_due == nullptr || handler_active == nullptr || sleep_after == nullptr ||
        printed_len == nullptr) {
        write_cstr(err, err_cap, "missing quanta record");
        return nullptr;
    }
    if (source == nullptr && len != 0) {
        write_cstr(err, err_cap, "missing source");
        return nullptr;
    }
    if (len > FERROAN_EXECUTOR_CHUNK_BYTES) {
        write_cstr(err, err_cap, "source exceeds the byte cap");
        return nullptr;
    }
    if (!std::isfinite(clock_step) || !std::isfinite(quanta) || clock_step < 0.0 || quanta <= 0.0) {
        write_cstr(err, err_cap, "clock is not finite");
        return nullptr;
    }

    std::lock_guard<std::mutex> guard(quanta_mutex());
    auto *session = new QuantaSession();
    session->clock.step = clock_step;
    session->quanta = quanta;
    try {
        init_builtins();
        const char *text = source == nullptr ? "" : reinterpret_cast<const char *>(source);
        std::string asset = Luau::compileAssetOrThrow(std::string(text, len), 0);
        Luau::BytecodeHeader header;
        size_t bytecode_start = 0;
        if (!Luau::readBytecodeHeader(asset.data(), asset.size(), header, bytecode_start)) {
            write_cstr(err, err_cap, "asset header did not parse");
            delete session;
            return nullptr;
        }
        if (header.isLSL || header.apiVersion != 0) {
            write_cstr(err, err_cap, "asset header does not match the environment");
            delete session;
            return nullptr;
        }
        HostCallbacks callbacks;
        callbacks.interruptInstallPolicy = InterruptInstallPolicy::Resident;
        callbacks.quantaClockProvider = StepClock::read;
        callbacks.populateEnvironment = populate_print;
        session->provisioner = std::make_shared<Provisioner<Script>>(callbacks);
        auto environment = session->provisioner->createEnvironment(false, 0);
        if (!environment || environment->getBaseState() == nullptr) {
            write_cstr(err, err_cap, "script environment did not open");
            delete session;
            return nullptr;
        }
        ImageConfig image_config;
        image_config.asset = asset.data();
        image_config.assetSize = asset.size();
        image_config.name = "quanta";
        session->image = session->provisioner->buildImage(std::move(environment), image_config);
        if (!session->image || !session->image->isValid()) {
            const char *why = session->image ? session->image->getError().c_str() : "script image did not build";
            if (why == nullptr || why[0] == '\0') {
                why = "script image did not build";
            }
            write_cstr(err, err_cap, why);
            delete session;
            return nullptr;
        }
        ScriptConfig script_config;
        script_config.hostContext = &session->record;
        session->script = session->provisioner->instantiateScript(session->image, script_config);
        if (!session->script || !session->script->loadDefaultState()) {
            write_cstr(err, err_cap, "default state did not load");
            delete session;
            return nullptr;
        }
        if (int code = step_session(session, false, err, err_cap)) {
            delete session;
            return nullptr;
        }
        *status = session->status;
        session_flags(session, yield_due, handler_active, sleep_after);
        if (copy_session_print(session, printed, printed_cap, printed_len, err, err_cap) != 0) {
            delete session;
            return nullptr;
        }
        return reinterpret_cast<FerroanQuanta *>(session);
    } catch (const std::exception &ex) {
        write_cstr(err, err_cap, ex.what());
        delete session;
        return nullptr;
    } catch (...) {
        write_cstr(err, err_cap, "script failed");
        delete session;
        return nullptr;
    }
}

extern "C" int ferroan_executor_quanta_resume(FerroanQuanta *handle, int *status, int *yield_due, int *handler_active,
                                              float *sleep_after, uint8_t *printed, size_t printed_cap,
                                              size_t *printed_len, char *err, size_t err_cap) {
    if (printed_len != nullptr) {
        *printed_len = 0;
    }
    if (handle == nullptr || status == nullptr || yield_due == nullptr || handler_active == nullptr ||
        sleep_after == nullptr || printed_len == nullptr) {
        write_cstr(err, err_cap, "missing quanta record");
        return 1;
    }
    std::lock_guard<std::mutex> guard(quanta_mutex());
    auto *session = reinterpret_cast<QuantaSession *>(handle);
    // A preempted script is parked. The next slice clears that sleep, which is
    // the pin's resume shape, and runs one window. The caller can run a
    // different script between these calls.
    bool clear = session->ran && session->status == static_cast<int>(HandlerRunStatus::Preempted);
    int code = step_session(session, clear, err, err_cap);
    *status = session->status;
    session_flags(session, yield_due, handler_active, sleep_after);
    if (code != 0) {
        return code;
    }
    return copy_session_print(session, printed, printed_cap, printed_len, err, err_cap);
}

extern "C" void ferroan_executor_quanta_close(FerroanQuanta *handle) {
    if (handle == nullptr) {
        return;
    }
    std::lock_guard<std::mutex> guard(quanta_mutex());
    delete reinterpret_cast<QuantaSession *>(handle);
}
