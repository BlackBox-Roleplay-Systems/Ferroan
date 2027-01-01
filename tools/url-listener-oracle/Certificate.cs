// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// The one certificate the recorder's TLS listener presents.

using System.Security.Cryptography;
using System.Security.Cryptography.X509Certificates;

namespace Ferroan.UrlListenerOracle;

/// <summary>
/// A self-signed certificate for "localhost", made by the recorder and thrown
/// away with it.
///
/// <para>
/// The pin's HTTPS listener will not start without one: <c>BaseHttpServer</c>'s
/// secure constructor loads a certificate from a path
/// (BaseHttpServer.cs 214-220, a PKCS#12 file or a bare certificate) and then
/// refuses a common name the certificate does not cover (BaseHttpServer.cs
/// 305-331, which reads the subject alternative names and falls back to the
/// subject's common name). The pin has no code that makes one, and the
/// recording must not depend on a certificate left on the host by whoever ran
/// it. So the recorder makes its own: RSA 2048, SHA-256, common name
/// <c>localhost</c>, written to a PKCS#12 file under the run's temporary
/// directory and deleted whether the recording ends, the run fails before it
/// can hand the path back, or the load that reads it back fails.
/// </para>
///
/// <para>
/// It carries no subject alternative name, and that is enough here: with none,
/// <c>load_cert</c> leaves the name lists empty and <c>CheckSSLCertHost</c>
/// falls through to the common name, which is <c>localhost</c> — the name the
/// recorder starts the listener with. The recorder's own client does not check
/// names either; it accepts the peer's certificate only when its raw bytes are
/// the ones it wrote (<see cref="Recorder"/>), so nothing in the run depends on
/// a validation the certificate would have to earn.
/// </para>
///
/// <para>
/// The certificate is not a secret and not a credential: it guards nothing, is
/// never presented to anything but the recorder's own client, and its private
/// key exists for the length of one run.
/// </para>
/// </summary>
internal static class Certificate
{
    /// <summary>The PKCS#12 password the pin's loader is handed.</summary>
    public const string Password = "ferroan-url-listener";

    /// <summary>The name the pin checks the certificate against, and the name the recorder connects to.</summary>
    public const string HostName = "localhost";

    /// <summary>A certificate on disk, and the same certificate in memory for the recorder's own client.</summary>
    public sealed record Issue(string Path, X509Certificate2 Certificate);

    /// <summary>
    /// Make the certificate, write it where the pin's loader can read it, and
    /// hand back both halves. The caller deletes <see cref="Issue.Path"/>.
    /// </summary>
    public static Issue Make()
    {
        using var rsa = RSA.Create(2048);
        var request = new CertificateRequest(
            "CN=" + HostName, rsa, HashAlgorithmName.SHA256, RSASignaturePadding.Pkcs1);

        // The pin reads the certificate's extensions to decide whether the name it
        // was given is covered (BaseHttpServer.cs 221-256). No subject alternative
        // name is added: the pin's SAN parsing skips an absent extension, and
        // CheckSSLCertHost then falls through to the common name (BaseHttpServer.cs
        // 305-331), which is the name the listener is started with.
        request.CertificateExtensions.Add(new X509BasicConstraintsExtension(false, false, 0, false));
        request.CertificateExtensions.Add(
            new X509KeyUsageExtension(
                X509KeyUsageFlags.DigitalSignature | X509KeyUsageFlags.KeyEncipherment, false));
        request.CertificateExtensions.Add(
            new X509EnhancedKeyUsageExtension(new OidCollection { new Oid("1.3.6.1.5.5.7.3.1") }, false));

        var notBefore = DateTimeOffset.UtcNow.AddDays(-1);
        var notAfter = DateTimeOffset.UtcNow.AddDays(365);
        using var issued = request.CreateSelfSigned(notBefore, notAfter);

        // A day back so the certificate is already valid when the pin loads it,
        // and a year forward so the run cannot outlive it.
        byte[] pkcs12 = issued.Export(X509ContentType.Pkcs12, Password);
        string path = Path.Combine(
            Path.GetTempPath(), "ferroan-url-listener-" + Guid.NewGuid().ToString("N") + ".pfx");
        File.WriteAllBytes(path, pkcs12);

        try
        {
            return new Issue(path, X509CertificateLoader.LoadPkcs12(pkcs12, Password));
        }
        catch
        {
            // The file is on disk and its path is about to leave with the exception:
            // the caller deletes the path of an `Issue` it was handed, and there is
            // no `Issue` to hand back. Left alone, a load that fails here puts a
            // PKCS#12 file in the temporary directory, and the run that hit it would
            // be cleaning up after a tool whose own summary says it does not. The
            // delete is guarded so that failing to delete cannot replace the load
            // failure, which is the reason the run is ending.
            try
            {
                File.Delete(path);
            }
            catch (Exception e)
            {
                Console.Error.WriteLine(
                    "url listener oracle: could not delete the certificate it failed to load: "
                    + e.GetType().Name + ": " + e.Message);
            }

            throw;
        }
    }
}