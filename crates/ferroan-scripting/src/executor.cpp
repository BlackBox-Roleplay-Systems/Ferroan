// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: GPL-3.0-or-later
//
// C++ shim over Linden's Executor. This is the D13 exception in D123.
// It is GPL-3.0-or-later and links the MIT engine. It does not go back
// into that tree. The Rust crate calls only the functions in
// ferroan_executor.h.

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

#include <atomic>
#include <cmath>
#include <cstddef>
#include <cstdint>
#include <cstdlib>
#include <cstring>
#include <exception>
#include <memory>
#include <mutex>
#include <random>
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

// The process-wide limit reporter (ferroan_executor.h). Rust installs it
// before the first call that runs a script; the shim calls it on the thread
// that runs the script when a native bound inside the shim refuses. The
// atomic makes the store and the load defined even if the two ever overlap.
static std::atomic<FerroanLimitReport> g_limit_report{nullptr};

extern "C" void ferroan_executor_set_limit_report(FerroanLimitReport report) {
    g_limit_report.store(report);
}

namespace {

// Report one native bound refusal. A hit before the reporter is installed is
// not reported; every Rust wrapper installs it before its first shim call.
void report_native_limit(uint64_t configured, uint64_t observed) {
    FerroanLimitReport report = g_limit_report.load();
    if (report != nullptr) {
        report(configured, observed);
    }
}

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

// ── P4.F1.6 (Q340): random numbers and keys ───────────────────────────────
// The bodies follow Phlox's LSLSystemAPI.cs at the OpenSim-Tranquillity pin
// in REFERENCES.md (7dbaf74dd6d4c520d31875b7e37a31fade29323a): llFrand at
// 1373, llGenerateKey at 16024, and iwIntRand, iwIntRandRange and
// iwFrandRange at 18485-18491. The C# sources are not copied. The row's
// compare is the range, the type and the equal-bound result; it does not
// compare bits, so the stream below is Ferroan's own and not Phlox's
// ThreadRandom, and several runs may differ in value and not in a verdict.
//
// The integer results push through luaSL_pushinteger, the engine's integer
// push (llsl.h 113), not luaSL_pushnativeinteger: the native one pushes a
// double on an SLua VM (lua_pushinteger, lapi.cpp 748-753), and then the
// engine's own GetListEntryType reads the result as a float. Phlox returns
// an LSL integer there, so the row's type compare needs the integer
// subtype. On an LSL VM the two pushes are the same call.

// One splitmix64 stream per thread, seeded from std::random_device. The
// script thread is the caller (D6 keeps the engine on it), and a second
// script thread draws its own numbers. No call starts a thread, keeps a
// handle, or reads anything outside this thread.
uint64_t random_u64() {
    static thread_local uint64_t state = [] {
        std::random_device device;
        return (static_cast<uint64_t>(device()) << 32) | static_cast<uint64_t>(device());
    }();
    state += 0x9E3779B97F4A7C15ULL;
    uint64_t z = state;
    z = (z ^ (z >> 30)) * 0xBF58476D1CE4E5B9ULL;
    z = (z ^ (z >> 27)) * 0x94D049BB133111EBULL;
    return z ^ (z >> 31);
}

// [0, 1), the shape of Random.NextDouble and of Phlox's llFrand factor.
double random_unit() {
    return static_cast<double>(random_u64() >> 11) * (1.0 / 9007199254740992.0);
}

// Uniform in 0 .. bound - 1 by rejection, so there is no modulo bias. Every
// path that calls it passes a bound of at least 1.
uint32_t random_below(uint32_t bound) {
    const uint64_t threshold = (0ULL - bound) % bound;
    uint64_t draw;
    do {
        draw = random_u64();
    } while (draw < threshold);
    return static_cast<uint32_t>(draw % bound);
}

// One argument as the number the call site passes: a number the LSL compiler
// has already coerced to the builtins' declared type, or the value an SLua
// script passed. The engine's lua_tonumberx also reads a numeric string, the
// way Phlox's ConvToInt and ConvToFloat parse one (SyscallShim.cs); anything
// else stops the script with a fault, the way a bad argument stops one there.
// luaL_error does not return.
double check_number(lua_State *L, int index, const char *name) {
    int is_number = 0;
    double value = lua_tonumberx(L, index, &is_number);
    if (is_number == 0) {
        luaL_error(L, "%s: expected a number", name);
    }
    return value;
}

// One integer argument. The LSL call site has coerced it into the 32-bit
// space; an SLua script may pass a wider finite number, which truncates and
// then wraps modulo 2^32 the way the engine's own pushes do (llsl.h 113).
int32_t check_int(lua_State *L, int index, const char *name) {
    double value = check_number(L, index, name);
    if (!std::isfinite(value)) {
        luaL_error(L, "%s: expected a finite number", name);
    }
    double truncated = std::trunc(value);
    if (truncated >= -2147483648.0 && truncated <= 2147483647.0) {
        return static_cast<int32_t>(truncated);
    }
    double wrapped = std::fmod(truncated, 4294967296.0);
    if (wrapped < 0.0) {
        wrapped += 4294967296.0;
    }
    uint32_t bits = static_cast<uint32_t>(wrapped);
    return bits <= 0x7FFFFFFFu
               ? static_cast<int32_t>(bits)
               : static_cast<int32_t>(static_cast<int64_t>(bits) - 0x100000000LL);
}

// Phlox 1373: (float)(ThreadRandom.NextDouble() * mag). The push narrows to
// float, as the cast does.
int ll_frand(lua_State *L) {
    float mag = static_cast<float>(check_number(L, 1, "llFrand"));
    luaSL_pushfloat(L, random_unit() * static_cast<double>(mag));
    return 1;
}

// Phlox 16024: UUID.Random().ToString(). Sixteen random bytes in the "d"
// form, pushed the way the engine pushes every key, the same call SLua's own
// GenerateKey makes. The string a script sees through tostring or a cast is
// the lowercase 8-4-4-4-12 hex with dashes, as OpenMetaverse's UUID formats.
int ll_generate_key(lua_State *L) {
    uint8_t bytes[16];
    for (int i = 0; i < 16; i += 4) {
        uint32_t word = static_cast<uint32_t>(random_u64());
        std::memcpy(&bytes[i], &word, 4);
    }
    luaSL_pushuuidbytes(L, bytes);
    return 1;
}

// Phlox 18485-18488: ThreadRandom.Next over 0 .. max inclusive, or the
// negation of that over max .. 0 when max is negative. The bound is clamped
// so the Next argument stays inside int.
int iw_int_rand(lua_State *L) {
    int32_t max = check_int(L, 1, "iwIntRand");
    int64_t bound = max < 0 ? static_cast<int64_t>(-(static_cast<int64_t>(max))) + 1
                            : static_cast<int64_t>(max) + 1;
    if (bound > INT32_MAX) {
        bound = INT32_MAX;
    }
    int32_t value = static_cast<int32_t>(random_below(static_cast<uint32_t>(bound)));
    if (max < 0) {
        value = -value;
    }
    luaSL_pushinteger(L, value);
    return 1;
}

// Phlox 18490: equal bounds return that bound; reversed bounds swap; the
// form is new Random().Next(min, max + 1), inclusive of max. At max
// 2147483647 the + 1 wraps to int.MinValue and Random.Next throws
// ArgumentOutOfRangeException unless min is that same value, in which case
// it returns it. The throw stops the script; the row records Phlox's shout
// and the stopped script, and the host raises the script error that stops a
// Ferroan script the same way, with Ferroan's own wording.
int iw_int_rand_range(lua_State *L) {
    int32_t min = check_int(L, 1, "iwIntRandRange");
    int32_t max = check_int(L, 2, "iwIntRandRange");
    if (min == max) {
        luaSL_pushinteger(L, min);
        return 1;
    }
    if (max < min) {
        int32_t swap = min;
        min = max;
        max = swap;
    }
    // The int wrap of max + 1, defined: the unsigned sum, then the
    // two's-complement reading.
    uint32_t raised = static_cast<uint32_t>(max) + 1u;
    int32_t limit =
        raised <= 0x7FFFFFFFu
            ? static_cast<int32_t>(raised)
            : static_cast<int32_t>(static_cast<int64_t>(raised) - 0x100000000LL);
    if (static_cast<int64_t>(min) > static_cast<int64_t>(limit)) {
        // Random.Next's ArgumentOutOfRangeException, whose text the pin's
        // runtime supplies: 'minValue' cannot be greater than maxValue.
        luaL_error(L, "iwIntRandRange: 'minValue' cannot be greater than maxValue");
    }
    if (min == limit) {
        // Next(int.MinValue, int.MinValue) returns that bound. The only
        // pair that reaches this arm is (int.MinValue, int.MaxValue).
        luaSL_pushinteger(L, min);
        return 1;
    }
    uint32_t span = static_cast<uint32_t>(max) - static_cast<uint32_t>(min) + 1u;
    int32_t value = static_cast<int32_t>(static_cast<int64_t>(min) +
                                         static_cast<int64_t>(random_below(span)));
    luaSL_pushinteger(L, value);
    return 1;
}

// Phlox 18491: equal bounds return that bound; reversed bounds swap; the
// form is NextDouble() * (max - min) + min, narrowed to float by the push.
// The arguments are the floats the LSL call site passes, and the span is
// the float subtraction Phlox makes before the double product.
int iw_frand_range(lua_State *L) {
    float min = static_cast<float>(check_number(L, 1, "iwFrandRange"));
    float max = static_cast<float>(check_number(L, 2, "iwFrandRange"));
    if (min == max) {
        luaSL_pushfloat(L, min);
        return 1;
    }
    if (max < min) {
        float swap = min;
        min = max;
        max = swap;
    }
    float span = max - min;
    luaSL_pushfloat(L, random_unit() * static_cast<double>(span) + static_cast<double>(min));
    return 1;
}

void register_random(lua_State *L, const char *table) {
    lua_getglobal(L, table);
    if (lua_istable(L, -1)) {
        lua_pushcfunction(L, ll_frand, "Frand");
        lua_rawsetfield(L, -2, "Frand");
        lua_pushcfunction(L, ll_generate_key, "GenerateKey");
        lua_rawsetfield(L, -2, "GenerateKey");
    }
    lua_pop(L, 1);
}

// The `iw` table (D10, D124): the grid-specific functions live there, not
// on Luau's stdlib. The engine does not create it, so this creates it when
// it is missing, the way a script's environment gets every other table.
void register_iw(lua_State *L) {
    lua_getglobal(L, "iw");
    if (!lua_istable(L, -1)) {
        lua_pop(L, 1);
        lua_newtable(L);
        lua_setglobal(L, "iw");
        lua_getglobal(L, "iw");
    }
    lua_pushcfunction(L, iw_int_rand, "IntRand");
    lua_rawsetfield(L, -2, "IntRand");
    lua_pushcfunction(L, iw_int_rand_range, "IntRandRange");
    lua_rawsetfield(L, -2, "IntRandRange");
    lua_pushcfunction(L, iw_frand_range, "FrandRange");
    lua_rawsetfield(L, -2, "FrandRange");
    lua_pop(L, 1);
}

// ── P4.F2.4b (Q358): list statistics and randomize ────────────────────────
// The bodies follow Phlox's LSLSystemAPI.cs at the OpenSim-Tranquillity pin
// in REFERENCES.md (7dbaf74dd6d4c520d31875b7e37a31fade29323a):
// llListStatistics at 16401-16437 and llListRandomize at 16189-16208, with
// the operation constants from DefaultConstants.cs 577-587 and the copies at
// LSLSystemAPI.cs 16391-16393. The C# sources are not copied.
//
// A list is read the way the engine's own list functions read one (lll.cpp):
// a table whose array part holds the elements. lua_objlen is the public form
// of the luaH_getn that GetListLength uses (lapi.cpp 626-640), and
// lua_rawgeti/lua_rawseti move array elements without touching the rest of
// the table. Nothing here starts a thread, keeps a handle, or reads anything
// outside the script's own data; the randomize stream is Q340's thread-local
// splitmix64, and the row compares the type and the length, not the
// permutation, so the stream is Ferroan's own and not Phlox's Random.
//
// The statistics arithmetic stays in double and casts to float once at the
// push, as the C# method does, and the sums run over the sorted list in the
// order .NET's Sum walks it. The shim compiles with -ffp-contract=off
// (build.rs), so no platform fuses a multiply into the variance add and
// moves the last bit away from the pin's.

// The LIST_STAT operations, as DefaultConstants.cs 577-587 numbers them.
// LIST_STAT_HARMONIC_MEAN is 100, not 10. The engine's builtins text carries
// no name for it, so the recording spells the value and the comment there
// names the constant (docs/found/Q358.md).
constexpr int kListStatRange = 0;
constexpr int kListStatMin = 1;
constexpr int kListStatMax = 2;
constexpr int kListStatMean = 3;
constexpr int kListStatMedian = 4;
constexpr int kListStatStdDev = 5;
constexpr int kListStatSum = 6;
constexpr int kListStatSumSquares = 7;
constexpr int kListStatNumCount = 8;
constexpr int kListStatGeometricMean = 9;
constexpr int kListStatHarmonicMean = 100;

bool is_stat_space(char c) {
    return c == ' ' || c == '\t' || c == '\n' || c == '\v' || c == '\f' || c == '\r';
}

// Case-insensitive compare of the whole remaining text against a lowercase
// word, for the NaN and Infinity forms Convert accepts. The length is the
// element's own, and an embedded NUL makes the text longer than the word:
// comparing past the word's terminator would read the literal's neighbours
// in the object file, and .NET rejects "nan\0", "NaN\0", "NaN\0\0" and
// "infinity\0" anyway (the probe in docs/found/Q358.md), so a length that
// is not the word's rejects and neither index can leave the literal.
bool stat_word(const char *text, size_t len, const char *word) {
    size_t word_len = strlen(word);
    if (len != word_len) {
        return false;
    }
    for (size_t i = 0; i < len; i++) {
        char c = text[i];
        if (c >= 'A' && c <= 'Z') {
            c = static_cast<char>(c - 'A' + 'a');
        }
        if (c != word[i]) {
            return false;
        }
    }
    return true;
}

bool is_stat_digit(char c) { return c >= '0' && c <= '9'; }

// The exact decimal-to-double conversion (Q358). .NET's Convert.ToDouble
// rounds the full digit string: the 2026-12-08 probe in docs/found/Q358.md
// records the pin resolving midpoints that differ in the twentieth
// significant digit, and agreeing with a correctly rounded parser on every
// one of the 142 probed cases. The code this replaced accumulated the
// mantissa in a double and multiplied by std::pow, which is inexact ("2.9"
// became 29 * 0.1 = 2.9000000000000004), loses subnormals ("5e-324" became
// 5 * 0 = 0) and turns a zero mantissa with an overflowing exponent into
// NaN ("0e999999" became 0 * infinity). The conversion here is exact: the
// digits accumulate into a base-2^32 big integer, two magnitude
// short-circuits (past 10^309 is infinity, below 10^-325 is zero, each with
// a factor of five of margin) bound the value's work, and the round-half-even
// decision, the subnormals and the overflow are exact integer comparisons.
// The accumulation is quadratic in the digit count, so the count itself is
// bounded before any of it runs: parse_stat_double refuses an element past
// kStatDigitBudget digits and reports it on script.stat-digits.
namespace stat_exact {

struct bigint {
    // Little-endian base 2^32. Zero is the empty vector; every producer
    // trims the top zero limb, so cmp and bitlen see normalized values.
    std::vector<uint32_t> d;

    bool is_zero() const { return d.empty(); }
    void trim() {
        while (!d.empty() && d.back() == 0) {
            d.pop_back();
        }
    }
};

size_t bitlen(const bigint &a) {
    if (a.d.empty()) {
        return 0;
    }
    uint32_t top = a.d.back();
    size_t bits = 0;
    while (top != 0) {
        top >>= 1;
        bits += 1;
    }
    return (a.d.size() - 1) * 32 + bits;
}

// Both operands must be trimmed: the limb counts then decide, and the top
// limbs differ as soon as the sizes match.
int cmp(const bigint &a, const bigint &b) {
    if (a.d.size() != b.d.size()) {
        return a.d.size() < b.d.size() ? -1 : 1;
    }
    for (size_t i = a.d.size(); i-- > 0;) {
        if (a.d[i] != b.d[i]) {
            return a.d[i] < b.d[i] ? -1 : 1;
        }
    }
    return 0;
}

// a = a * m + add with m and add below 2^32: a limb product plus the carry
// is at most (2^32 - 1)^2 + 2^32 - 1 + 2^32 - 1 < 2^64, so uint64_t holds
// every step.
void mul_add(bigint &a, uint64_t m, uint64_t add) {
    uint64_t carry = add;
    for (uint32_t &limb : a.d) {
        uint64_t cur = static_cast<uint64_t>(limb) * m + carry;
        limb = static_cast<uint32_t>(cur);
        carry = cur >> 32;
    }
    while (carry != 0) {
        a.d.push_back(static_cast<uint32_t>(carry));
        carry >>= 32;
    }
}

bigint shl_copy(const bigint &a, size_t bits) {
    bigint r;
    if (a.is_zero()) {
        return r;
    }
    if (bits == 0) {
        r.d = a.d;
        return r;
    }
    size_t words = bits / 32;
    size_t rem = bits % 32;
    // The bit shift can push one carry limb past the word shift, so the
    // buffer carries room for it and trim takes it back off when zero.
    r.d.assign(a.d.size() + words + (rem != 0 ? 1 : 0), 0u);
    if (rem == 0) {
        for (size_t i = 0; i < a.d.size(); i++) {
            r.d[i + words] = a.d[i];
        }
    } else {
        uint32_t carry = 0;
        for (size_t i = 0; i < a.d.size(); i++) {
            uint32_t cur = (a.d[i] << rem) | carry;
            carry = a.d[i] >> (32 - rem);
            r.d[i + words] = cur;
        }
        r.d[a.d.size() + words] = carry;
    }
    r.trim();
    return r;
}

bigint shr_copy(const bigint &a, size_t bits) {
    bigint r;
    size_t words = bits / 32;
    size_t rem = bits % 32;
    if (words >= a.d.size()) {
        return r;
    }
    r.d.assign(a.d.begin() + static_cast<ptrdiff_t>(words), a.d.end());
    if (rem != 0) {
        uint32_t carry = 0;
        for (size_t i = r.d.size(); i-- > 0;) {
            uint32_t cur = (r.d[i] >> rem) | carry;
            carry = r.d[i] << (32 - rem);
            r.d[i] = cur;
        }
    }
    r.trim();
    return r;
}

// a -= b; the callers only subtract a value they compared as not bigger.
void sub_assign(bigint &a, const bigint &b) {
    int64_t borrow = 0;
    for (size_t i = 0; i < a.d.size(); i++) {
        int64_t b_limb = (i < b.d.size()) ? static_cast<int64_t>(b.d[i]) : 0;
        int64_t cur = static_cast<int64_t>(a.d[i]) - b_limb - borrow;
        if (cur < 0) {
            cur += int64_t(1) << 32;
            borrow = 1;
        } else {
            borrow = 0;
        }
        a.d[i] = static_cast<uint32_t>(cur);
    }
    a.trim();
}

void set_bit(bigint &a, size_t pos) {
    if (a.d.size() <= pos / 32) {
        a.d.resize(pos / 32 + 1, 0u);
    }
    a.d[pos / 32] |= uint32_t(1) << (pos % 32);
}

bool bit_at(const bigint &a, size_t pos) {
    if (pos / 32 >= a.d.size()) {
        return false;
    }
    return ((a.d[pos / 32] >> (pos % 32)) & 1u) != 0;
}

// Whether any bit of a below position pos is set (the rounding's sticky).
bool any_below(const bigint &a, size_t pos) {
    size_t word = pos / 32;
    size_t rem = pos % 32;
    for (size_t i = 0; i < word && i < a.d.size(); i++) {
        if (a.d[i] != 0) {
            return true;
        }
    }
    if (word < a.d.size()) {
        uint32_t mask = (rem == 0) ? 0u : static_cast<uint32_t>((uint64_t(1) << rem) - 1);
        if ((a.d[word] & mask) != 0) {
            return true;
        }
    }
    return false;
}

// The value of a bigint of at most 64 bits; every caller here scales the
// value to 53 or 54 bits before dividing, so the quotient fits.
uint64_t to_u64(const bigint &a) {
    uint64_t v = 0;
    for (size_t i = a.d.size(); i-- > 0;) {
        v = (v << 32) | a.d[i];
    }
    return v;
}

bigint pow10(size_t n) {
    bigint r;
    r.d.push_back(1u);
    while (n >= 9) {
        mul_add(r, 1000000000u, 0u);
        n -= 9;
    }
    for (size_t i = 0; i < n; i++) {
        mul_add(r, 10u, 0u);
    }
    return r;
}

// (q, r) with n = q * dv + r and 0 <= r < dv; dv is positive. The callers
// scale the value to 53 bits first, so the quotient has at most 54 bits and
// the loop runs at most 54 times, each step one shift and compare of the
// divisor; the operand sizes never enter the loop count.
void divmod(const bigint &n, const bigint &dv, bigint &q, bigint &r) {
    int hi = static_cast<int>(bitlen(n)) - static_cast<int>(bitlen(dv));
    if (hi < 0) {
        q.d.clear();
        r = n;
        return;
    }
    q.d.assign(static_cast<size_t>(hi) / 32 + 1, 0u);
    r = n;
    for (int i = hi; i >= 0; i--) {
        bigint term = shl_copy(dv, static_cast<size_t>(i));
        if (cmp(term, r) <= 0) {
            sub_assign(r, term);
            set_bit(q, static_cast<size_t>(i));
        }
    }
    q.trim();
}

// The correctly rounded bits of negative * m * 10^scale, m nonzero and
// trimmed of trailing zero digits. The magnitude short-circuits have run,
// so a nonnegative scale implies at most 309 mantissa digits and a product
// below 10^310.
uint64_t to_bits(const bigint &m, int64_t scale, bool negative) {
    const uint64_t sign_bit = negative ? (uint64_t(1) << 63) : 0;
    const uint64_t inf_bits = sign_bit | (uint64_t(0x7FF) << 52);
    if (scale >= 0) {
        bigint p = m;
        for (int64_t i = 0; i < scale; i++) {
            mul_add(p, 10u, 0u);
        }
        int64_t e = static_cast<int64_t>(bitlen(p)) - 1;
        if (e >= 1024) {
            return inf_bits;
        }
        int64_t shift = e - 52;
        uint64_t s;
        if (shift >= 0) {
            bigint q = shr_copy(p, static_cast<size_t>(shift));
            uint64_t qv = to_u64(q);
            bool up = false;
            if (shift > 0) {
                // R vs half: the bit at shift-1 is the rounding bit, any
                // bit below it is the sticky, and the tie breaks to even.
                bool half_bit = bit_at(p, static_cast<size_t>(shift - 1));
                bool sticky = any_below(p, static_cast<size_t>(shift - 1));
                up = half_bit && (sticky || (qv & 1u) != 0);
            }
            s = qv + (up ? 1 : 0);
        } else {
            // The value is an integer below 2^53: exact, no rounding.
            bigint q = shl_copy(p, static_cast<size_t>(-shift));
            s = to_u64(q);
        }
        if (s == (uint64_t(1) << 53)) {
            s >>= 1;
            e += 1;
        }
        if (e >= 1024) {
            return inf_bits;
        }
        return sign_bit | (static_cast<uint64_t>(e + 1023) << 52) | (s - (uint64_t(1) << 52));
    }
    int64_t d = -scale;
    bigint b = pow10(static_cast<size_t>(d));
    // e = floor(log2(m / b)). The bit lengths put e within one of
    // bitlen(m) - bitlen(b) - 1 (log2(m) and log2(b) each live in a
    // one-bit window), and the exact comparisons correct it; m / b is
    // compared against 2^t by shifting whichever side is an integer.
    int64_t e = static_cast<int64_t>(bitlen(m)) - static_cast<int64_t>(bitlen(b)) - 1;
    auto cmp_v_pow2 = [&](int64_t t) -> int {
        if (t >= 0) {
            return cmp(m, shl_copy(b, static_cast<size_t>(t)));
        }
        return cmp(shl_copy(m, static_cast<size_t>(-t)), b);
    };
    while (cmp_v_pow2(e) < 0) {
        e -= 1;
    }
    while (cmp_v_pow2(e + 1) >= 0) {
        e += 1;
    }
    if (e >= 1024) {
        return inf_bits;
    }
    if (e <= -1023) {
        // Subnormal or zero: the fixed scale 2^1074, the same rounding on
        // the exact remainder. A mantissa that rounds to 2^52 units is the
        // smallest normal; one that rounds to zero keeps the sign.
        bigint n = shl_copy(m, 1074);
        bigint q, r;
        divmod(n, b, q, r);
        uint64_t qv = to_u64(q);
        int c = cmp(shl_copy(r, 1), b);
        bool up = c > 0 || (c == 0 && (qv & 1u) != 0);
        uint64_t s = qv + (up ? 1 : 0);
        if (s == 0) {
            return sign_bit;
        }
        if (s < (uint64_t(1) << 52)) {
            return sign_bit | s;
        }
        return sign_bit | (uint64_t(1) << 52);
    }
    int64_t k = 52 - e;
    bigint n, dv;
    if (k >= 0) {
        n = shl_copy(m, static_cast<size_t>(k));
        dv = b;
    } else {
        n = m;
        dv = shl_copy(b, static_cast<size_t>(-k));
    }
    bigint q, r;
    divmod(n, dv, q, r);
    uint64_t qv = to_u64(q);
    int c = cmp(shl_copy(r, 1), dv);
    bool up = c > 0 || (c == 0 && (qv & 1u) != 0);
    uint64_t s = qv + (up ? 1 : 0);
    if (s == (uint64_t(1) << 53)) {
        s >>= 1;
        e += 1;
    }
    if (e >= 1024) {
        return inf_bits;
    }
    return sign_bit | (static_cast<uint64_t>(e + 1023) << 52) | (s - (uint64_t(1) << 52));
}

double bits_to_double(uint64_t bits) {
    double v;
    std::memcpy(&v, &bits, sizeof(v));
    return v;
}

}  // namespace stat_exact

// The digit budget of one string element (script.stat-digits,
// docs/LIMITS.md). The exact conversion is quadratic in the digit count, so
// the count is bounded before the work starts: an element that would collect
// more digits than this is refused and reported, not converted. The number is
// Ferroan's own and not a compiler limit: the SLua engine's compiler carries
// no string-literal refusal (its 4,096 is ConstantFolding.cpp's
// kConstantFoldStringLimit, which skips folding a concatenation past it and
// refuses nothing), so a source literal past the budget reaches this refusal
// and script.chunk-bytes is the bound on a literal's length.
// `yengine.string-chars` is the YEngine token stream's (tokenize.rs), a
// different compiler and not the path this function runs under.
constexpr size_t kStatDigitBudget = 4096;

// Convert.ToDouble of one string element. The grammar is the .NET 10 probe
// under the culture the oracle harness runs, recorded in docs/found/Q358.md:
// surrounding ASCII whitespace is trimmed — the pin's number path trims the
// same U+0009-U+000D and U+0020 set, and only its keyword path trims Unicode
// whitespace through Trim(), so the closeness question 5 of the plan leaves
// open is keyword-only — an optional sign, then
// NaN or Infinity case-insensitively, or a decimal number in which a comma
// may follow a digit in the integer part — .NET accepted "1,000", "1,2,3",
// "1,,2", "1," and "3," and refused ",5", "1a000", "1 000", "1,2.3,4",
// "1..2", "1e" and "1.5e3.5". After a number, whitespace and then NUL bytes,
// in that order, is the whole remainder: the probe's "3\0" and "3 \0" are the
// number, its "3\0x" and "0x10\0" are not, and a whitespace after a NUL
// throws — "3\0 ", "3\0\t", "3 \0 ", " 3\0 " and "3\0\0 " are all refused,
// because the pin consumes the trailing whitespace and then requires
// everything left to be NUL, never the other way round. The keyword path
// above refuses every NUL form the probe lists. A string that
// does not parse returns false, and the caller drops it the way the pin's
// catch drops it — which is also what an element past kStatDigitBudget
// digits gets, after script.stat-digits reports it. The digit run accumulates
// exactly into a big integer and the conversion rounds it the way the pin's
// runtime rounds the full digit string (the stat_exact block above; the
// 2026-12-08 probe in docs/found/Q358.md).
bool parse_stat_double(const char *text, size_t len, double *out) {
    size_t begin = 0;
    while (begin < len && is_stat_space(text[begin])) {
        begin += 1;
    }
    // No trailing trim here: the decimal path walks the string's own end and
    // takes its trailing whitespace and NULs in that order (below), and the
    // keyword path trims its own end, because the pin's Trim() runs before
    // the word compare and not before the number.
    const char *s = text + begin;
    size_t n = len - begin;
    if (n == 0) {
        return false;
    }
    size_t p = 0;
    bool negative = false;
    if (s[p] == '+' || s[p] == '-') {
        negative = s[p] == '-';
        p += 1;
    }
    size_t kend = n;
    while (kend > p && is_stat_space(s[kend - 1])) {
        kend -= 1;
    }
    size_t rest = kend - p;
    if (rest >= 3 && stat_word(s + p, rest, "nan")) {
        *out = std::nan("");
        return true;
    }
    if (rest >= 8 && stat_word(s + p, rest, "infinity")) {
        *out = negative ? -INFINITY : INFINITY;
        return true;
    }
    std::vector<char> digits;
    bool saw_digit = false;
    int64_t scale = 0;
    // Digits past the budget: counted, never collected. The walk still runs
    // to the end so the report can name the element's full digit count, and
    // the refusal happens after the grammar checks below, so a string that
    // would not parse anyway is refused without a report.
    size_t past_budget = 0;
    if (p < n && is_stat_digit(s[p])) {
        while (p < n) {
            if (is_stat_digit(s[p])) {
                if (digits.size() < kStatDigitBudget) {
                    digits.push_back(s[p]);
                } else {
                    past_budget += 1;
                }
                saw_digit = true;
                p += 1;
            } else if (s[p] == ',') {
                // A comma after a digit: between digits, in a run, or last.
                p += 1;
            } else {
                break;
            }
        }
    }
    if (p < n && s[p] == '.') {
        p += 1;
        bool fraction_digit = false;
        while (p < n && is_stat_digit(s[p])) {
            if (digits.size() < kStatDigitBudget) {
                digits.push_back(s[p]);
            } else {
                past_budget += 1;
            }
            scale -= 1;
            saw_digit = true;
            fraction_digit = true;
            p += 1;
        }
        if (!fraction_digit && !saw_digit) {
            // "." alone, and ".e5", are not numbers.
            return false;
        }
    }
    if (p < n && (s[p] == 'e' || s[p] == 'E')) {
        p += 1;
        int exponent_sign = 1;
        if (p < n && (s[p] == '+' || s[p] == '-')) {
            exponent_sign = s[p] == '-' ? -1 : 1;
            p += 1;
        }
        if (p >= n || !is_stat_digit(s[p])) {
            // "1e" and "1e+" are not numbers.
            return false;
        }
        int exponent = 0;
        while (p < n && is_stat_digit(s[p])) {
            // Clamped: an exponent past the double range scales to the
            // infinity or zero .NET gives, and the clamp keeps the count
            // itself from overflowing.
            if (exponent < 10000) {
                exponent = exponent * 10 + (s[p] - '0');
            }
            p += 1;
        }
        scale += exponent_sign * exponent;
    }
    // The pin's trailing grammar: after the number, whitespace, then NUL
    // bytes, in that order, and nothing else ("3\0" is 3, "3 \0" is 3,
    // "3\0\0" is 3). A whitespace after a NUL is not ("3\0 " and "3 \0 "
    // throw: the pin consumes the trailing whitespace, then requires
    // everything left to be NUL). A digit after the run still fails the
    // length check below ("1 000", "3\0x"), and a string without a digit
    // was already refused by the saw_digit check.
    while (p < n && is_stat_space(s[p])) {
        p += 1;
    }
    while (p < n && s[p] == '\0') {
        p += 1;
    }
    if (p != n || !saw_digit) {
        // Trailing junk ("1 000", "1;000", "0x10") or no digit at all.
        return false;
    }
    if (past_budget != 0) {
        // The element's digit count crossed kStatDigitBudget, so the exact
        // conversion's quadratic work would run on a script-built string.
        // Refuse it here — before any bigint work — the way an unparsable
        // string is refused, and report the hit (script.stat-digits). The
        // observed value is the full digit count the element collected.
        report_native_limit(kStatDigitBudget,
                            static_cast<uint64_t>(kStatDigitBudget) +
                                static_cast<uint64_t>(past_budget));
        return false;
    }
    // The exact conversion. Leading zero digits do not change the value;
    // trailing ones leave it to the exponent, and taking them off first
    // keeps the mantissa (and the work) minimal. A mantissa of all zeros is
    // plus or minus zero whatever the exponent does, which is where the old
    // code turned "0e999999" into 0 * infinity = NaN.
    size_t first = 0;
    while (first < digits.size() && digits[first] == '0') {
        first += 1;
    }
    if (first == digits.size()) {
        *out = negative ? -0.0 : 0.0;
        return true;
    }
    size_t last = digits.size();
    while (last > first && digits[last - 1] == '0') {
        last -= 1;
    }
    scale += static_cast<int64_t>(digits.size() - last);
    size_t ndigits = last - first;
    if (static_cast<int64_t>(ndigits) - 1 + scale >= 309) {
        // At least 10^309: past the overflow midpoint (about 1.7977e308)
        // with a factor of five to spare, so the pin's infinity is certain.
        *out = negative ? -INFINITY : INFINITY;
        return true;
    }
    if (static_cast<int64_t>(ndigits) + scale <= -325) {
        // Below 10^-325, under the half-subnormal 2^-1075 (about 2.47e-324)
        // with a factor of twenty to spare: the pin's zero is certain.
        *out = negative ? -0.0 : 0.0;
        return true;
    }
    stat_exact::bigint m;
    static const uint64_t kPow9[10] = {1u,
                                       10u,
                                       100u,
                                       1000u,
                                       10000u,
                                       100000u,
                                       1000000u,
                                       10000000u,
                                       100000000u,
                                       1000000000u};
    for (size_t i = first; i < last;) {
        size_t chunk = (last - i < 9) ? (last - i) : 9;
        uint64_t v = 0;
        for (size_t j = 0; j < chunk; j++) {
            v = v * 10u + static_cast<uint64_t>(digits[i + j] - '0');
        }
        stat_exact::mul_add(m, kPow9[chunk], v);
        i += chunk;
    }
    *out = stat_exact::bits_to_double(stat_exact::to_bits(m, scale, negative));
    return true;
}

// The pin's sort order (LSLSystemAPI.cs 16408, nums.Sort()). List<double>.
// Sort() reaches the runtime's own ArraySortHelper<double> with the default
// comparer: SortUtils.MoveNansToFront swaps every NaN to the front — the
// swaps also permute the numbers behind it — and IntroSort then runs over
// the rest with the raw double comparisons, which hold no NaN there. The
// order is deterministic, not left to an unstable sort: the 2- and
// 3-element swap networks, the insertion sort to 16 elements, the
// median-of-three partition and the heapsort fallback decide every
// arrangement, so ["0","-0"] sorts as [+0,-0] and ["0","-0",-1] as
// [-1,-0,+0]. -0.0 and +0.0 compare equal to the raw < and >, and the
// algorithm's own moves, not a tie-break, order the two zeros — the review
// of 2026-12-08 showed the old "-0 first" comparator and the "the six-digit
// text cannot show it" claim both wrong: llAtan2 prints a zero's sign as
// 3.141593 / -3.141593, and the recording anchors the orders with it.
// This block ports the algorithm from
// src/libraries/System.Private.CoreLib/src/System/Collections/Generic/
// ArraySortHelper.cs at dotnet/runtime tag v10.0.14 (the file is identical
// at v10.0.15 and on the release/10.0 branch; MIT, Copyright (c) .NET
// Foundation and Contributors, licenses/dotnet-runtime-MIT.txt). The C#
// source is not copied; the port was compared bit for bit against
// List<double>.Sort() on the installed runtime over 3,025 lists of 0 to 40
// doubles — NaN payloads, both zeros, both infinities and heavy duplicates
// included — and docs/found/Q358.md carries the battery.
namespace stat_sort {

// Array.IntrosortSizeThreshold (Array.cs 25): a partition of 16 or fewer
// elements takes the small-case networks and the insertion sort instead of
// partitioning.
constexpr size_t kThreshold = 16;

// SwapIfGreater, the strict-greater swap the networks use. The region holds
// no NaN after the pre-pass, so the raw > is the runtime's own comparison
// (LessThan and GreaterThan, ArraySortHelper.cs 571-606).
void swap_if_greater(double *nums, size_t i, size_t j) {
    if (nums[i] > nums[j]) {
        double t = nums[i];
        nums[i] = nums[j];
        nums[j] = t;
    }
}

// SortUtils.MoveNansToFront (ArraySortHelper.cs 1111-1139), keys only:
// each NaN swaps to the front in order and the swaps also permute the
// numbers behind it; the count of NaNs returns. The port keeps the
// permutations because the pin's order keeps them.
size_t move_nans_to_front(double *nums, size_t len) {
    size_t left = 0;
    for (size_t i = 0; i < len; i++) {
        if (std::isnan(nums[i])) {
            double t = nums[left];
            nums[left] = nums[i];
            nums[i] = t;
            left += 1;
        }
    }
    return left;
}

// InsertionSort (ArraySortHelper.cs 545-560): each element walks left while
// it is strictly less than what it passes, the raw LessThan.
void insertion_sort(double *nums, size_t len) {
    for (size_t i = 0; i + 1 < len; i++) {
        double t = nums[i + 1];
        int64_t j = static_cast<int64_t>(i);
        while (j >= 0 && t < nums[static_cast<size_t>(j)]) {
            nums[static_cast<size_t>(j) + 1] = nums[static_cast<size_t>(j)];
            j -= 1;
        }
        nums[static_cast<size_t>(j) + 1] = t;
    }
}

// DownHeap and HeapSort (ArraySortHelper.cs 507-543), the depth-limit
// fallback, the same heap the runtime's with the raw LessThan.
void down_heap(double *nums, size_t i, size_t n) {
    double d = nums[i - 1];
    while (i <= n / 2) {
        size_t child = 2 * i;
        if (child < n && nums[child - 1] < nums[child]) {
            child += 1;
        }
        if (!(d < nums[child - 1])) {
            break;
        }
        nums[i - 1] = nums[child - 1];
        i = child;
    }
    nums[i - 1] = d;
}

void heap_sort(double *nums, size_t n) {
    for (size_t i = n / 2; i >= 1; i--) {
        down_heap(nums, i, n);
    }
    for (size_t i = n; i > 1; i--) {
        double t = nums[0];
        nums[0] = nums[i - 1];
        nums[i - 1] = t;
        down_heap(nums, 1, i - 1);
    }
}

// PickPivotAndPartition (ArraySortHelper.cs 458-505): the median of the
// first, middle and last element becomes the pivot value, moved to hi-1,
// and the two scans run under the runtime's own guards — the left below
// hi-1, the right above 0 — so neither scan needs a sentinel. len is above
// kThreshold when this runs.
size_t pick_pivot_and_partition(double *nums, size_t len) {
    size_t hi = len - 1;
    size_t middle = hi / 2;
    swap_if_greater(nums, 0, middle);
    swap_if_greater(nums, 0, hi);
    swap_if_greater(nums, middle, hi);
    double pivot = nums[middle];
    double t = nums[middle];
    nums[middle] = nums[hi - 1];
    nums[hi - 1] = t;
    size_t left = 0;
    size_t right = hi - 1;
    while (left < right) {
        // The runtime's pre-increment scan: the guard first, then the step,
        // then the comparison, and the step stays when the comparison ends
        // the scan.
        while (left < hi - 1) {
            left += 1;
            if (!(pivot > nums[left])) {
                break;
            }
        }
        while (right > 0) {
            right -= 1;
            if (!(pivot < nums[right])) {
                break;
            }
        }
        if (left >= right) {
            break;
        }
        t = nums[left];
        nums[left] = nums[right];
        nums[right] = t;
    }
    if (left != hi - 1) {
        t = nums[left];
        nums[left] = nums[hi - 1];
        nums[hi - 1] = t;
    }
    return left;
}

// IntroSort (ArraySortHelper.cs 411-456): the threshold partitions take the
// 2- and 3-element networks and the insertion sort, a spent depth limit
// takes the heap sort, and above that the median-of-three partition runs —
// the right side recursing with the decremented limit, the left side
// looping. The depth limit bounds the recursion, so no stack grows past it.
void intro_sort(double *nums, size_t len, int depth_limit) {
    size_t partition_size = len;
    while (partition_size > 1) {
        if (partition_size <= kThreshold) {
            if (partition_size == 2) {
                swap_if_greater(nums, 0, 1);
                return;
            }
            if (partition_size == 3) {
                swap_if_greater(nums, 0, 1);
                swap_if_greater(nums, 0, 2);
                swap_if_greater(nums, 1, 2);
                return;
            }
            insertion_sort(nums, partition_size);
            return;
        }
        if (depth_limit == 0) {
            heap_sort(nums, partition_size);
            return;
        }
        depth_limit -= 1;
        size_t p = pick_pivot_and_partition(nums, partition_size);
        intro_sort(nums + p + 1, partition_size - p - 1, depth_limit);
        partition_size = p;
    }
}

// BitOperations.Log2, the floor of the binary logarithm.
int log2_floor(uint64_t v) {
    int r = 0;
    while (v > 1) {
        v >>= 1;
        r += 1;
    }
    return r;
}

// GenericArraySortHelper<double>.Sort (ArraySortHelper.cs 283-313) with the
// default comparer, the path List<double>.Sort() reaches: the NaN pre-pass
// first, then IntroSort over the numbers behind it with the depth limit
// 2 * (Log2(length) + 1) over the pre-passed length.
void sort(double *nums, size_t len) {
    if (len <= 1) {
        return;
    }
    size_t nan_left = move_nans_to_front(nums, len);
    if (nan_left == len) {
        return;
    }
    size_t rest = len - nan_left;
    intro_sort(nums + nan_left, rest, 2 * (log2_floor(rest) + 1));
}

}  // namespace stat_sort

// The length of an LSL list, or -1 when the argument is not one. Phlox's
// parameter is an LSLList; an SLua script that passes anything else stops the
// script here the way a bad argument stops one on the pin.
int stat_list_length(lua_State *L, int index) {
    if (lua_isnil(L, index)) {
        return -1;
    }
    luaL_checktype(L, index, LUA_TTABLE);
    return lua_objlen(L, index);
}

// One collection pass of llListStatistics: every element of the list, read
// and converted the way the pin's Convert.ToDouble does (LSLSystemAPI.cs
// 16405-16406), written to out[0..] in element order, and the count
// returned. The element order is preserved because the pin sorts before the
// operations (16408) and the ported sort reads equal values' order from the
// input. out holds len slots and the pass writes at most one per element.
// A key element goes through the engine's own list-element cast, which
// allocates on the Lua heap: a closure and its debug name for the call
// (lapi.cpp 843-862), and a string for a compressed key's text (llsl.cpp
// 480-495). Under the script's memory limit an allocation raises "not enough
// memory" by longjmp (LUA_USE_LONGJMP), so the caller must keep `out` in
// memory the raise cannot strand: the Lua-owned buffer of the key path, or
// — when the scan in ll_list_statistics found no key element and the cast
// never runs — the shim's own vector, where nothing below allocates.
static size_t collect_stats(lua_State *L, int len, double *out) {
    size_t count = 0;
    for (int i = 0; i < len; i++) {
        lua_rawgeti(L, 2, i + 1);
        uint8_t type = luaSL_lsl_type(L, -1);
        if (type == static_cast<uint8_t>(LSLIType::LST_INTEGER)) {
            int is_number = 0;
            int value = lua_tointegerx(L, -1, &is_number);
            if (is_number != 0) {
                out[count++] = static_cast<double>(value);
            }
        } else if (type == static_cast<uint8_t>(LSLIType::LST_FLOATINGPOINT)) {
            int is_number = 0;
            double value = lua_tonumberx(L, -1, &is_number);
            if (is_number != 0) {
                out[count++] = value;
            }
        } else if (type == static_cast<uint8_t>(LSLIType::LST_STRING)) {
            size_t text_len = 0;
            const char *text = lua_tolstring(L, -1, &text_len);
            double value = 0.0;
            if (text != nullptr && parse_stat_double(text, text_len, &value)) {
                out[count++] = value;
            }
        } else if (type == static_cast<uint8_t>(LSLIType::LST_KEY)) {
            // Phlox stores a key in a list as its string (LSLSystemAPI.cs
            // 16126-16129, and PhloxExecutionScheduler.cs 3419's default key
            // is UUID.Zero.ToString()), so Convert.ToDouble parses a key's
            // text like any string. The engine's own list accessors cast an
            // element through lsl_cast_list_elem (lll.cpp 167-186) and the
            // shim does the same: a compressed key's text is the 36-character
            // hyphenated UUID, which does not parse and drops as the pin
            // drops it, and an uncompressed key — (key)"3" — parses like the
            // string it is.
            lua_pushcfunction(L, lsl_cast_list_elem, "lsl_cast_list_elem");
            lua_pushvalue(L, -2);
            luaSL_pushinteger(L, static_cast<int>(LSLIType::LST_STRING));
            lua_call(L, 2, 1);
            size_t text_len = 0;
            const char *text = lua_tolstring(L, -1, &text_len);
            double value = 0.0;
            if (text != nullptr && parse_stat_double(text, text_len, &value)) {
                out[count++] = value;
            }
            lua_pop(L, 1);
        } else if (type == static_cast<uint8_t>(LSLIType::LST_NULL)) {
            // Convert.ToDouble(null) is 0, so a null element counts as zero.
            out[count++] = 0.0;
        }
        // A vector, a rotation or anything else throws inside
        // Convert.ToDouble, and the catch drops it.
        lua_pop(L, 1);
    }
    return count;
}

// The result of one operation over the sorted numbers, Phlox 16408-16436:
// the ends and the ranges read the sorted array, the means walk it, an empty
// list or a list with no numbers is 0 (16403 and 16407), and an unknown
// operation is 0 (16436).
static double stat_result(int32_t operation, const double *nums, size_t count) {
    if (count == 0) {
        return 0.0;
    }
    double result = 0.0;
    switch (operation) {
        case kListStatRange:
            result = nums[count - 1] - nums[0];
            break;
        case kListStatMin:
            result = nums[0];
            break;
        case kListStatMax:
            result = nums[count - 1];
            break;
        case kListStatMean: {
            double sum = 0.0;
            for (size_t j = 0; j < count; j++) {
                sum += nums[j];
            }
            result = sum / static_cast<double>(count);
            break;
        }
        case kListStatMedian: {
            size_t m = count / 2;
            result = (count % 2 == 0) ? (nums[m - 1] + nums[m]) / 2.0 : nums[m];
            break;
        }
        case kListStatStdDev: {
            // Phlox 16416-16422: the sample deviation, and 0 for fewer than
            // two numbers, where the formula would divide 0 by 0.
            if (count >= 2) {
                double sum = 0.0;
                for (size_t j = 0; j < count; j++) {
                    sum += nums[j];
                }
                double mean = sum / static_cast<double>(count);
                double variance = 0.0;
                for (size_t j = 0; j < count; j++) {
                    double n = nums[j];
                    variance += (n - mean) * (n - mean);
                }
                result = std::sqrt(variance / static_cast<double>(count - 1));
            }
            break;
        }
        case kListStatSum: {
            double sum = 0.0;
            for (size_t j = 0; j < count; j++) {
                sum += nums[j];
            }
            result = sum;
            break;
        }
        case kListStatSumSquares: {
            double squares = 0.0;
            for (size_t j = 0; j < count; j++) {
                squares += nums[j] * nums[j];
            }
            result = squares;
            break;
        }
        case kListStatNumCount:
            result = static_cast<double>(count);
            break;
        case kListStatGeometricMean: {
            // Phlox 16426-16430: exp(log(product) / n). Math.Log of a
            // negative product is NaN, and NaN stays NaN through the exp.
            double product = 1.0;
            for (size_t j = 0; j < count; j++) {
                product *= nums[j];
            }
            result = std::exp(std::log(product) / static_cast<double>(count));
            break;
        }
        case kListStatHarmonicMean: {
            // Phlox 16431-16435: n / sum(1/x). A zero element makes the sum
            // infinite and the mean 0; a sum of zero gives the infinity a
            // double division gives.
            double reciprocals = 0.0;
            for (size_t j = 0; j < count; j++) {
                reciprocals += 1.0 / nums[j];
            }
            result = static_cast<double>(count) / reciprocals;
            break;
        }
        default:
            // An unknown operation is 0.
            break;
    }
    return result;
}

// Phlox 16401-16437. Every element goes through Convert.ToDouble (16405-
// 16406): an int or a float is counted, a string that parses is counted, a
// string that does not throws and the catch drops it, a null is 0, a key is
// its text and parses like a string (16126-16129), and a vector or a rotation
// throws and is dropped. An empty list or a list with
// no numbers is 0 (16403 and 16407). The list is sorted before the operations
// (16408), and the sums walk it in that order. An unknown operation is 0
// (16436). The result casts to float once, at the push.
//
// The collected numbers live in memory chosen by the list's keys, because
// the key cast allocates and an allocation under the script's memory limit
// raises by longjmp: a list holding a key collects into a Lua-owned buffer,
// which the engine's GC frees when the raise unwinds the call and across
// which no C++ object with a destructor is alive; a list without one
// collects into the shim's vector exactly as before, because that pass
// allocates nothing on the Lua heap. The 9 December 2026 review measured
// the single-storage shape this replaces: the key cast raised over the live
// vector on every refused call, the longjmp skipped its destructor, and a
// script grew the region process's native heap without bound by looping a
// pcall.
int ll_list_statistics(lua_State *L) {
    int32_t operation = check_int(L, 1, "llListStatistics");
    int len = stat_list_length(L, 2);
    if (len <= 0) {
        // A null list is 0, and so is a zero-length one.
        luaSL_pushfloat(L, 0.0f);
        return 1;
    }
    // The scan reads the element types and allocates nothing, so it runs
    // before any storage exists and no raise can strand any. It stops at the
    // first key. The list cannot change under the call: nothing below runs
    // script code, the raw gets bypass metamethods, and the script thread is
    // the only thread on the state.
    bool has_keys = false;
    for (int i = 0; i < len; i++) {
        lua_rawgeti(L, 2, i + 1);
        has_keys = luaSL_lsl_type(L, -1) == static_cast<uint8_t>(LSLIType::LST_KEY);
        lua_pop(L, 1);
        if (has_keys) {
            break;
        }
    }
    if (has_keys) {
        // The buffer is the call's own memory, owned by the engine's GC and
        // rooted on the stack for the pass: a raise inside the cast unwinds
        // cleanly and the buffer goes with it. lua_newbuffer raises rather
        // than returning null, its data is 8-byte aligned (Buffer's
        // alignas(8), lobject.h 358-365) and the engine's GC does not move
        // objects, so the pointer stays valid across the pass's calls. The
        // size is the list's own, and the list's own memory already paid for
        // it at construction; over the limit the buffer refuses the call the
        // way the cast refused it before, without the leak.
        double *nums =
            static_cast<double *>(lua_newbuffer(L, static_cast<size_t>(len) * sizeof(double)));
        size_t count = collect_stats(L, len, nums);
        stat_sort::sort(nums, count);
        double result = stat_result(operation, nums, count);
        lua_pop(L, 1);
        luaSL_pushfloat(L, static_cast<float>(result));
        return 1;
    }
    // The vector is constructed at the list's own length so collect_stats
    // writes into elements that exist: a reserve-only vector has size 0, and
    // writing through data() past size() is out of bounds by the standard
    // though the allocation is there (the pre-fix push_back loop grew the
    // size inside the reserved capacity; the mechanical conversion to
    // `out[count++]` has to construct the elements itself). The elements
    // past `count` are never read — the sort and the operations take the
    // count alone. Nothing in this branch raises (the scan excluded the key),
    // so no destructor crosses a longjmp here, and the vector's memory is
    // native, not charged against the script's limit.
    std::vector<double> nums(static_cast<size_t>(len));
    size_t count = collect_stats(L, len, nums.data());
    stat_sort::sort(nums.data(), count);
    double result = stat_result(operation, nums.data(), count);
    luaSL_pushfloat(L, static_cast<float>(result));
    return 1;
}

// A new table with the same elements in the same order. Phlox 16193-16194
// copies the data into a new list; the engine's own list functions clone for
// the same reason (lll.cpp 349-353).
void copy_list_elements(lua_State *L, int src, int len) {
    lua_createtable(L, len, 0);
    for (int i = 0; i < len; i++) {
        lua_rawgeti(L, src, i + 1);
        lua_rawseti(L, -2, i + 1);
    }
}

// Phlox 16189-16208. A null source is an empty list and a zero-length source
// is returned as it is (16191). A stride of 0 or less becomes 1 (16192). A
// length that equals the stride, or that the stride does not divide, is a
// copy in the same order (16193-16194). Otherwise the stride chunks take a
// Fisher-Yates shuffle on a fresh Random (16198-16203) and the result is
// rebuilt chunk by chunk (16204-16208); the stream is Q340's thread-local
// splitmix64, because the row compares the type and the length, not the
// permutation.
int ll_list_randomize(lua_State *L) {
    int32_t stride = check_int(L, 2, "llListRandomize");
    int len = stat_list_length(L, 1);
    if (len < 0) {
        lua_newtable(L);
        return 1;
    }
    if (len == 0) {
        lua_pushvalue(L, 1);
        return 1;
    }
    if (stride <= 0) {
        stride = 1;
    }
    if (len == stride || len % stride != 0) {
        copy_list_elements(L, 1, len);
        return 1;
    }
    int chunks = len / stride;
    // The permutation lives in a Lua-owned buffer for the reason the
    // statistics key path gives: lua_createtable below allocates on the Lua
    // heap and the script's memory limit refuses it by longjmp, and a
    // std::vector alive across that raise strands its buffer with its
    // destructor skipped ([csetjmp.syn]). The buffer is the call's own
    // memory, rooted on the stack, 8-byte aligned and unmoving for the pass;
    // lua_newbuffer raises before anything else exists, and the shuffle and
    // the rebuild below allocate nothing on the Lua heap beyond the table,
    // so no raise strands anything.
    int32_t *order =
        static_cast<int32_t *>(lua_newbuffer(L, static_cast<size_t>(chunks) * sizeof(int32_t)));
    for (int32_t i = 0; i < chunks; i++) {
        order[static_cast<size_t>(i)] = i;
    }
    for (int32_t i = chunks - 1; i >= 1; i--) {
        int32_t idx = static_cast<int32_t>(random_below(static_cast<uint32_t>(i + 1)));
        int32_t swap = order[static_cast<size_t>(i)];
        order[static_cast<size_t>(i)] = order[static_cast<size_t>(idx)];
        order[static_cast<size_t>(idx)] = swap;
    }
    lua_createtable(L, len, 0);
    for (int32_t i = 0; i < chunks; i++) {
        for (int32_t j = 0; j < stride; j++) {
            lua_rawgeti(L, 1, order[static_cast<size_t>(i)] * stride + j + 1);
            lua_rawseti(L, -2, i * stride + j + 1);
        }
    }
    return 1;
}

void register_list_stats(lua_State *L, const char *table) {
    lua_getglobal(L, table);
    if (lua_istable(L, -1)) {
        lua_pushcfunction(L, ll_list_statistics, "ListStatistics");
        lua_rawsetfield(L, -2, "ListStatistics");
        lua_pushcfunction(L, ll_list_randomize, "ListRandomize");
        lua_rawsetfield(L, -2, "ListRandomize");
    }
    lua_pop(L, 1);
}

// A script run here sees the memory functions too, so LSL `llGetMemoryLimit`
// and SLua `ll.GetMemoryLimit` work beside `Say`, `GetRegionFPS` and
// `GetRegionTimeDilation`. The random numbers and keys (P4.F1.6) join them,
// the list statistics and randomize (P4.F2.4b) join them, and the `iw` table
// exists for the SLua scripts that call it. An LSL script cannot call an
// `iw*` name: the engine's builtins table declares only the `ll` family, and
// an undeclared name is a parse error.
void populate_say(IEnvironment &environment, lua_State *L) {
    populate_memory(environment, L);
    register_say(L, "ll");
    register_say(L, "llcompat");
    register_random(L, "ll");
    register_random(L, "llcompat");
    register_list_stats(L, "ll");
    register_list_stats(L, "llcompat");
    register_iw(L);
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
    // flight, then call state_entry.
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

// A quanta script sees the memory functions too, the same bindings the
// default script and ordinary evaluation install.
void populate_print(IEnvironment &environment, lua_State *L) {
    populate_memory(environment, L);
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
