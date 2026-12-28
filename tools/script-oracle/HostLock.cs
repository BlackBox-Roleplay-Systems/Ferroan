// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// The host lock two script-oracle runs on one computer take turns with (Q840).
//
// A few sets use something of which the host has only one: http-requests binds
// six fixed loopback TCP ports and probes an eighth closed, and linkinventory
// deleted and recreated a fixed directory under the host's temp directory for
// each of its three sections. Two runs started on one computer reached those at
// the same time and one died with "Address already in use" (measured: lane S,
// Q503) or pulled a bytecode folder out from under the other. The numbers are
// in the recordings, so they stay; the runs take turns instead.
//
// Q853 moved linkinventory's folder out of the host's temp directory and into a
// folder of its own under each run's run root, inside the recording child's own
// work folder — not into the child's working directory, which every child
// deliberately shares because the pin loads its service assemblies by bare dll
// name from there (`SceneHelpers.cs` 102 and 220). The second collision above
// therefore no longer arises from it. Its lock is left standing: the ports below
// are still the host's, and Q853 did not re-measure what else the set shares
// with another run.
//
// One lock for the whole host, on one file every worktree and every user of the
// host finds: /tmp/ferroan-script-oracle-host.lock on Linux and macOS,
// %PROGRAMDATA%\ferroan\script-oracle-host.lock on Windows (the user's temp
// directory when ProgramData is not writable), and FERROAN_SCRIPT_ORACLE_LOCK
// overrides the path for a test. The lock is the operating system's: flock(2)
// on Linux and macOS, LockFileEx on Windows, and either way the system releases
// it when the holding process dies by any means, so a killed run never blocks
// the next one. On Unix the descriptor comes from libc's open(2), not from
// .NET's path-based open: the framework takes a share lock of its own there,
// and that lock collides with the holder's flock, so a waiter measured here
// failed to open the file at all and never read the holder's header.
//
// The holder writes a 256-byte header at the front of the file — its pid, host,
// the UTC instant it took the lock, the action and the set it is running — and
// a waiter reads that header on every retry, saying once a minute who holds the
// lock. On Windows the lock covers the file from byte 256 on, so the header
// stays readable while the lock is held. A run that waits past its bound
// (FERROAN_SCRIPT_ORACLE_LOCK_TIMEOUT seconds, 1800 by default) stops with
// HostContentionException and the exit code ContentionExitCode, which the Rust
// runner (xtask/src/access_oracle.rs) names as host contention: the run recorded
// nothing, so the stop is not a difference to the recording.
//
// `hostlock probe|hold <seconds>|wait <seconds>` is the tool's own witness for
// this behaviour, runnable against the built tool without a recording run.

using System.Diagnostics;
using System.Globalization;
using System.Runtime.InteropServices;
using System.Text;
using Microsoft.Win32.SafeHandles;

namespace Ferroan.ScriptOracle;

/// <summary>
/// A run stopped because something of which the host has only one is held
/// elsewhere: a fixed TCP port another program holds, or the host lock another
/// run holds past this run's wait. The run recorded nothing, so the stop is not
/// a difference to the recording; the tool answers
/// <see cref="HostLock.ContentionExitCode"/> and the runner names the code.
/// </summary>
internal sealed class HostContentionException : Exception
{
    public HostContentionException(string message) : base(message) { }
}

/// <summary>
/// The whole-host lock and its wait (Q840). The file comment above carries the
/// design; this is the mechanism.
/// </summary>
internal static class HostLock
{
    /// <summary>
    /// The exit code the tool answers with when it stops on host contention.
    /// The Rust runner's copy of this number is `ORACLE_HOST_CONTENTION_EXIT`
    /// in xtask/src/access_oracle.rs; the two must agree.
    /// </summary>
    public const int ContentionExitCode = 3;

    private const string UnixLockPath = "/tmp/ferroan-script-oracle-host.lock";
    private const string WindowsLockFolder = "ferroan";
    private const string WindowsLockName = "script-oracle-host.lock";
    private const string WindowsTempFallbackName = "ferroan-script-oracle-host.lock";
    private const string LockPathVariable = "FERROAN_SCRIPT_ORACLE_LOCK";
    private const string TimeoutVariable = "FERROAN_SCRIPT_ORACLE_LOCK_TIMEOUT";
    private const int DefaultTimeoutSeconds = 1800;
    private const int MaxTimeoutSeconds = 86_400;

    /// <summary>The header every holder writes at the front of the lock file, NUL-padded to this many bytes.</summary>
    private const int HeaderBytes = 256;

    /// <summary>
    /// The Windows lock covers the file from the end of the header to one
    /// megabyte past it, so a waiter can read the header while the lock is held.
    /// Locking past the end of the file is allowed.
    /// </summary>
    private const int WindowsLockSpanBytes = 1 << 20;

    /// <summary>The wait says once a minute who holds the lock, the first line at once.</summary>
    private const int AnnounceSeconds = 60;

    /// <summary>The wait retries the lock every second.</summary>
    private const int RetryMilliseconds = 1000;

    /// <summary>
    /// How long a refusal to open the lock file is retried before the run stops
    /// naming it. The creator of the file widens its mode past the process
    /// umask a moment after creating it, and a second run started at the same
    /// instant can meet the narrow window; past this long the refusal is real.
    /// </summary>
    private const int PermissionRetrySeconds = 10;

    // open(2): O_RDWR is 2 on both hosts, O_CREAT differs (0o100 on Linux,
    // 0o1000 on macOS), and the mode is what the creator asks for — the
    // process umask narrows it and fchmod widens it back to 0o666, so every
    // user of the host can open the one file the runs take turns with.
    private const int UnixOpenRdWr = 2;
    private const int UnixOpenCreatLinux = 64;
    private const int UnixOpenCreatMacos = 512;
    private const uint UnixLockFileMode = 438;
    private const int ErrnoPerm = 1;
    private const int ErrnoAcces = 13;

    // flock(2): LOCK_EX, LOCK_NB, LOCK_UN, and the errnos that mean "busy, try
    // again" rather than "this host cannot do it".
    private const int FlockExclusive = 2;
    private const int FlockNonBlocking = 4;
    private const int FlockUnlock = 8;
    private const int ErrnoIntr = 4;
    private const int ErrnoAgain = 11;
    private const int ErrnoDeadlk = 35;

    // LockFileEx: LOCKFILE_FAIL_IMMEDIATELY, LOCKFILE_EXCLUSIVE_LOCK, and the
    // two Win32 errors that mean "busy, try again".
    private const uint WinLockFailImmediately = 1;
    private const uint WinLockExclusive = 2;
    private const int WinErrorLockViolation = 33;
    private const int WinErrorIoPending = 997;

    [DllImport("kernel32", SetLastError = true)]
    private static extern bool LockFileEx(IntPtr handle, uint flags, uint reserved,
        uint bytesLow, uint bytesHigh, ref NativeOverlapped overlapped);

    [DllImport("kernel32", SetLastError = true)]
    private static extern bool UnlockFile(IntPtr handle, uint reserved,
        uint bytesLow, uint bytesHigh, ref NativeOverlapped overlapped);

    [UnmanagedFunctionPointer(CallingConvention.Cdecl, CharSet = CharSet.Ansi)]
    private delegate int OpenNative(string path, int flags, uint mode);

    [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
    private delegate int FchmodNative(int fileDescriptor, uint mode);

    [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
    private delegate int FlockNative(int fileDescriptor, int operation);

    private static readonly (IntPtr Library, OpenNative Open, FchmodNative Fchmod, FlockNative Flock) NativeApi = LoadNative();

    private static (IntPtr Library, OpenNative Open, FchmodNative Fchmod, FlockNative Flock) LoadNative()
    {
        // Linux resolves "libc" and "libc.so.6"; macOS resolves the two system
        // names below through the dyld shared cache. The first candidate that
        // carries every symbol wins; a host without one is reported at the
        // first acquire. `open` and `fchmod` are here because .NET's own
        // path-based open takes a share lock of its own on Unix, and that lock
        // collides with the holder's flock: a waiter would fail to open the
        // file at all and never reach the holder's header. libc's open takes no
        // share lock, so the descriptor comes from it directly.
        foreach (string candidate in new[] { "libc", "libc.so.6", "libSystem.dylib", "libSystem.B.dylib" })
        {
            try
            {
                if (NativeLibrary.TryLoad(candidate, out IntPtr library) && library != IntPtr.Zero)
                {
                    IntPtr open = NativeLibrary.GetExport(library, "open");
                    IntPtr fchmod = NativeLibrary.GetExport(library, "fchmod");
                    IntPtr flock = NativeLibrary.GetExport(library, "flock");
                    if (open != IntPtr.Zero && fchmod != IntPtr.Zero && flock != IntPtr.Zero)
                        return (library,
                            Marshal.GetDelegateForFunctionPointer<OpenNative>(open),
                            Marshal.GetDelegateForFunctionPointer<FchmodNative>(fchmod),
                            Marshal.GetDelegateForFunctionPointer<FlockNative>(flock));
                }
            }
            catch (Exception e) when (e is DllNotFoundException or EntryPointNotFoundException)
            {
            }
        }
        return (IntPtr.Zero, null, null, null);
    }

    /// <summary>
    /// Takes the host lock for <paramref name="what"/>, waiting while another
    /// run holds it: saying once a minute who holds it, and stopping with
    /// <see cref="HostContentionException"/> past <paramref name="timeoutSeconds"/>
    /// (null: the environment's bound, 1800 seconds by default).
    /// <paramref name="waiting"/>, when the caller has one, runs before every
    /// retry of the wait and not at all when the lock is taken at once: a
    /// side-by-side run's child uses it to keep its busy file fresh, so the
    /// parent's per-set bound measures the set's recording and not the wait for a
    /// lock another run holds, which has its own bound and its own answer (Q853).
    /// The returned object releases the lock; the system releases it too when
    /// this process dies, lock or no release.
    /// </summary>
    public static IDisposable Acquire(string action, string what, int? timeoutSeconds = null, Action? waiting = null)
    {
        string path = LockFilePath();
        int timeout = timeoutSeconds ?? TimeoutSeconds();
        var waited = Stopwatch.StartNew();
        int nextAnnounce = 0;
        double? permissionSince = null;
        while (true)
        {
            TakeResult take = TryTake(path, action, what);
            if (take.Held != null)
            {
                int seconds = (int)waited.Elapsed.TotalSeconds;
                Console.Out.WriteLine(seconds > 0
                    ? $"script oracle: host lock acquired for {what} after {seconds} s of waiting (this run is pid {Environment.ProcessId})"
                    : $"script oracle: host lock acquired for {what} (this run is pid {Environment.ProcessId})");
                return take.Held;
            }
            double elapsed = waited.Elapsed.TotalSeconds;
            string state = take.Refusal != null ? take.Refusal : DescribeHolder(take.Busy);
            if (take.Refusal != null)
            {
                // A refusal that is not contention — the file cannot be opened,
                // or the lock call failed. A refusal on opening the file is
                // retried for a moment (the creator's mode window, and a
                // transient descriptor shortage); past that, and every other
                // refusal at once, the run stops naming it.
                if (!take.Refusal.StartsWith("the lock file", StringComparison.Ordinal))
                    throw new HostContentionException($"could not take the host lock: {take.Refusal}");
                permissionSince ??= elapsed;
                if (elapsed - permissionSince >= PermissionRetrySeconds)
                    throw new HostContentionException($"could not take the host lock: {take.Refusal}");
            }
            if ((int)elapsed >= nextAnnounce)
            {
                Console.Out.WriteLine($"script oracle: waiting for the host lock — {state}; this run has waited {(int)elapsed} s of at most {timeout} s, and it says so once a minute while it waits");
                nextAnnounce = (int)elapsed + AnnounceSeconds;
            }
            if (elapsed >= timeout)
                throw new HostContentionException($"gave up waiting for the host lock after {timeout} s; the last state read from {path} was: {state}. A lock the system holds for a process is released when that process dies, so a holder this long is a run still going — check the pid above before removing the file.");
            // The caller's chance to say it is still alive and still waiting for
            // this lock and not hung on its own set, before the wait goes on.
            waiting?.Invoke();
            Thread.Sleep(RetryMilliseconds);
        }
    }

    /// <summary>
    /// `hostlock probe|hold <seconds>|wait <seconds>`: the tool's own witness
    /// for the lock, runnable against the built tool without a recording run.
    /// probe answers 0 when the lock is free and 3 when another run holds it,
    /// naming the holder; hold takes the lock and keeps it for the given
    /// seconds, so a kill of that pid witnesses the system's release; wait takes
    /// the lock within the given seconds, saying once a minute who holds it, and
    /// answers 3 when the wait runs out.
    /// </summary>
    public static int RunTool(string[] args)
    {
        if (args.Length < 2)
        {
            Console.Error.WriteLine("usage: ScriptOracle hostlock probe|hold <seconds>|wait <seconds>");
            return 2;
        }
        switch (args[1])
        {
            case "probe":
            {
                string path = LockFilePath();
                TakeResult take = TryTake(path, "hostlock", "probe");
                if (take.Held != null)
                {
                    take.Held.Dispose();
                    Console.Out.WriteLine($"script oracle: host lock is free ({path})");
                    return 0;
                }
                Console.Out.WriteLine($"script oracle: host lock is held — {take.Refusal ?? DescribeHolder(take.Busy)} ({path})");
                return ContentionExitCode;
            }
            case "hold":
            case "wait":
            {
                if (args.Length != 3
                    || !int.TryParse(args[2], NumberStyles.Integer, CultureInfo.InvariantCulture, out int seconds)
                    || seconds is < 1 or > MaxTimeoutSeconds)
                {
                    Console.Error.WriteLine($"usage: ScriptOracle hostlock {args[1]} <seconds from 1 to {MaxTimeoutSeconds}>");
                    return 2;
                }
                try
                {
                    if (args[1] == "hold")
                    {
                        using (Acquire("hostlock", "hold"))
                        {
                            Console.Out.WriteLine($"script oracle: host lock held by pid {Environment.ProcessId} for {seconds} s — kill that pid to witness the system's release, or let it end");
                            Thread.Sleep(seconds * 1000);
                        }
                        Console.Out.WriteLine("script oracle: host lock released");
                        return 0;
                    }
                    using (Acquire("hostlock", "wait", seconds))
                    {
                        Console.Out.WriteLine("script oracle: the wait ended with the lock taken");
                        return 0;
                    }
                }
                catch (HostContentionException e)
                {
                    Console.Error.WriteLine("script oracle: " + e.Message);
                    return ContentionExitCode;
                }
            }
            default:
                Console.Error.WriteLine("usage: ScriptOracle hostlock probe|hold <seconds>|wait <seconds>");
                return 2;
        }
    }

    // ── The mechanism ─────────────────────────────────────────────────────────

    /// <summary>One attempt at the lock: taken, busy (with the holder's header), or refused.</summary>
    private sealed class TakeResult
    {
        /// <summary>The lock, when this attempt took it.</summary>
        public Held Held;

        /// <summary>The holder's header text, when the lock is held by someone else.</summary>
        public string Busy;

        /// <summary>Why the attempt itself failed, when it failed for a reason that is not contention.</summary>
        public string Refusal;

        public static TakeResult Taken(Held held) => new() { Held = held };
        public static TakeResult IsBusy(string holder) => new() { Busy = holder };
        public static TakeResult Refused(string reason) => new() { Refusal = reason };
    }

    /// <summary>The held lock: releasing it unlocks, and closing the stream ends the attempt.</summary>
    private sealed class Held : IDisposable
    {
        private readonly FileStream m_stream;
        private readonly Action m_release;

        public Held(FileStream stream, Action release)
        {
            m_stream = stream;
            m_release = release;
        }

        public void Dispose()
        {
            m_release();
            m_stream.Dispose();
        }
    }

    private static TakeResult TryTake(string path, string action, string what)
    {
        FileStream stream;
        try
        {
            stream = OpenLockFile(path);
        }
        catch (UnauthorizedAccessException)
        {
            return TakeResult.Refused(OperatingSystem.IsWindows()
                ? $"the lock file {path} is not writable by this account; on a host more than one account runs the tool from, an administrator should grant this account Modify on its folder, or {LockPathVariable} should name a path every account can write — until then, accounts do not take turns with each other"
                : $"the lock file {path} is not writable by this user; its owner or root should run chmod 0666 {path}, or {LockPathVariable} should name a path this user can write");
        }
        catch (IOException e)
        {
            return TakeResult.Refused($"the lock file {path} could not be opened: {e.Message}");
        }
        catch (PlatformNotSupportedException e)
        {
            return TakeResult.Refused(e.Message);
        }

        bool taken = false;
        try
        {
            if (OperatingSystem.IsWindows())
            {
                IntPtr handle = stream.SafeFileHandle.DangerousGetHandle();
                NativeOverlapped overlapped = new() { OffsetLow = HeaderBytes, OffsetHigh = 0 };
                if (LockFileEx(handle, WinLockExclusive | WinLockFailImmediately, 0,
                        WindowsLockSpanBytes, 0, ref overlapped))
                {
                    WriteHeader(stream, action, what);
                    taken = true;
                    return TakeResult.Taken(new Held(stream, () =>
                    {
                        NativeOverlapped release = new() { OffsetLow = HeaderBytes, OffsetHigh = 0 };
                        UnlockFile(handle, 0, WindowsLockSpanBytes, 0, ref release);
                    }));
                }
                int error = Marshal.GetLastWin32Error();
                if (error is WinErrorLockViolation or WinErrorIoPending)
                    return TakeResult.IsBusy(ReadHolder(stream));
                return TakeResult.Refused($"LockFileEx on {path} failed with Win32 error {error}");
            }

            // The stream is alive for the whole attempt, so the handle stays a
            // live descriptor for the flock calls below; closing it in the
            // finally ends this attempt, and closing a descriptor releases the
            // lock with it.
            int fd = (int)stream.SafeFileHandle.DangerousGetHandle();
            if (NativeApi.Flock is null)
                return TakeResult.Refused("this host's C library exposes no flock, so the script oracle cannot take the host lock here");
            int rc = NativeApi.Flock(fd, FlockExclusive | FlockNonBlocking);
            if (rc == 0)
            {
                WriteHeader(stream, action, what);
                taken = true;
                return TakeResult.Taken(new Held(stream, () => NativeApi.Flock(fd, FlockUnlock)));
            }
            int errno = Marshal.GetLastPInvokeError();
            if (errno is ErrnoIntr or ErrnoAgain or ErrnoDeadlk)
                return TakeResult.IsBusy(ReadHolder(stream));
            return TakeResult.Refused($"flock on {path} failed with errno {errno}");
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException)
        {
            return TakeResult.Refused($"the lock file {path} could not be locked: {e.Message}");
        }
        finally
        {
            if (!taken) stream.Dispose();
        }
    }

    private static FileStream OpenLockFile(string path)
    {
        if (!OperatingSystem.IsWindows())
        {
            // The raw-descriptor path, and the reason `open` is resolved from
            // the C library above: .NET's own path-based open takes a share
            // lock of its own on Unix, and that lock collides with the holder's
            // flock, so a waiter would fail to open the file at all and never
            // read the holder's header. libc's open takes no share lock, and
            // fchmod widens the mode past the process umask so every user of
            // the host can open the one file. The framework never locks a
            // descriptor it was handed, so the stream below carries only the
            // header I/O and the descriptor's lifetime.
            if (NativeApi.Open is null || NativeApi.Fchmod is null)
                throw new PlatformNotSupportedException("this host's C library exposes no open or fchmod for the script oracle's host lock");
            int creat = OperatingSystem.IsMacOS() ? UnixOpenCreatMacos : UnixOpenCreatLinux;
            int fd = NativeApi.Open(path, UnixOpenRdWr | creat, UnixLockFileMode);
            if (fd < 0)
            {
                int errno = Marshal.GetLastPInvokeError();
                if (errno is ErrnoPerm or ErrnoAcces)
                    throw new UnauthorizedAccessException($"the lock file {path} is not writable by this user (errno {errno})");
                throw new IOException($"the lock file {path} could not be opened (errno {errno})");
            }
            // Best effort: a file this user does not own keeps the mode it has,
            // and the open above already said whether that mode admits this user.
            NativeApi.Fchmod(fd, UnixLockFileMode);
            return new FileStream(new SafeFileHandle((IntPtr)fd, ownsHandle: true), FileAccess.ReadWrite);
        }
        return new(path, FileMode.OpenOrCreate, FileAccess.ReadWrite, FileShare.ReadWrite);
    }

    private static void WriteHeader(FileStream stream, string action, string what)
    {
        string text = $"pid={Environment.ProcessId} host={Environment.MachineName} since={DateTime.UtcNow:yyyy-MM-ddTHH:mm:ss}Z action={action} what={what}";
        if (text.Length > HeaderBytes - 1)
            text = text[..(HeaderBytes - 1)];
        byte[] bytes = new byte[HeaderBytes];
        byte[] encoded = Encoding.UTF8.GetBytes(text);
        Array.Copy(encoded, bytes, Math.Min(encoded.Length, HeaderBytes - 1));
        stream.Position = 0;
        stream.Write(bytes, 0, bytes.Length);
        stream.Flush();
    }

    private static string ReadHolder(FileStream stream)
    {
        try
        {
            stream.Position = 0;
            byte[] buffer = new byte[HeaderBytes];
            int read = 0;
            while (read < buffer.Length)
            {
                int got = stream.Read(buffer, read, buffer.Length - read);
                if (got <= 0) break;
                read += got;
            }
            int end = buffer.AsSpan(0, read).IndexOfAny((byte)0, (byte)'\n');
            string text = Encoding.UTF8.GetString(buffer, 0, end < 0 ? read : end).Trim();
            return text.Length == 0 ? null : text;
        }
        catch (IOException)
        {
            return null;
        }
    }

    private static string DescribeHolder(string header)
    {
        if (string.IsNullOrEmpty(header))
            return "no holder information in the lock file (a holder that died between attempts releases the lock at once, and the next attempt takes it)";
        var fields = new Dictionary<string, string>(StringComparer.Ordinal);
        foreach (string part in header.Split(' ', StringSplitOptions.RemoveEmptyEntries))
        {
            int equals = part.IndexOf('=');
            if (equals > 0) fields[part[..equals]] = part[(equals + 1)..];
        }
        fields.TryGetValue("pid", out string pid);
        fields.TryGetValue("host", out string host);
        fields.TryGetValue("since", out string since);
        fields.TryGetValue("action", out string action);
        fields.TryGetValue("what", out string what);
        return $"pid {pid ?? "?"} on host {host ?? "?"} has held it since {since ?? "?"} (running {action ?? "?"}/{what ?? "?"})";
    }

    private static string LockFilePath()
    {
        string configured = Environment.GetEnvironmentVariable(LockPathVariable);
        if (!string.IsNullOrEmpty(configured))
            return Path.GetFullPath(configured);
        if (OperatingSystem.IsWindows())
        {
            string programData = Environment.GetEnvironmentVariable("ProgramData");
            if (!string.IsNullOrEmpty(programData))
            {
                try
                {
                    string folder = Path.Combine(programData, WindowsLockFolder);
                    Directory.CreateDirectory(folder);
                    return Path.Combine(folder, WindowsLockName);
                }
                catch (Exception e) when (e is UnauthorizedAccessException or IOException)
                {
                    // ProgramData is not writable for this user; the lock falls
                    // back to the user's temp directory, which every run of this
                    // user finds. Two users on one Windows host then take turns
                    // within themselves, not across.
                }
            }
            return Path.Combine(Path.GetTempPath(), WindowsTempFallbackName);
        }
        return UnixLockPath;
    }

    private static int TimeoutSeconds()
    {
        string raw = Environment.GetEnvironmentVariable(TimeoutVariable);
        if (string.IsNullOrEmpty(raw)) return DefaultTimeoutSeconds;
        if (int.TryParse(raw, NumberStyles.Integer, CultureInfo.InvariantCulture, out int seconds)
            && seconds is >= 1 and <= MaxTimeoutSeconds)
            return seconds;
        Console.Error.WriteLine($"script oracle: ignoring {TimeoutVariable}='{raw}' (a whole number of seconds from 1 to {MaxTimeoutSeconds}); using {DefaultTimeoutSeconds}");
        return DefaultTimeoutSeconds;
    }
}