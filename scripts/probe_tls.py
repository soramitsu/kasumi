"""TLS policy for isolated Kasumi smoke probes and their loopback fixtures."""
import os
from pathlib import Path
import sys
import tempfile

GROUP = "X25519MLKEM768"
SUITES = ("TLS_AES_256_GCM_SHA384", "TLS_CHACHA20_POLY1305_SHA256")
_profile = None


def initialize(*, external_fixture=False):
    """Call at probe startup, before hashlib or ssl initializes OpenSSL."""
    global _profile
    profile = "external-server" if external_fixture else "kasumi"
    if _profile is not None:
        if profile != _profile:
            raise RuntimeError("the TLS probe profile is fixed for this process")
        return
    if "_hashlib" in sys.modules or "_ssl" in sys.modules:
        raise RuntimeError("start the hybrid TLS probe in a fresh Python process with -I -B -S")
    # Use OpenSSL's system_default even when Python can set groups directly.
    # Kasumi also restricts the signature scheme. The isolated JWKS fixture
    # represents an external service, which chooses its own certificate.
    signatures = "" if external_fixture else "SignatureAlgorithms = mldsa65\n"
    with tempfile.TemporaryDirectory(prefix="kasumi-tls-") as directory:
        config = Path(directory) / "openssl.cnf"
        config.write_text(
            "config_diagnostics = 1\nopenssl_conf = init\n"
            "[init]\nssl_conf = ssl\n[ssl]\nsystem_default = probe\n"
            f"[probe]\nGroups = {GROUP}\nCiphersuites = {':'.join(SUITES)}\n{signatures}",
            encoding="ascii",
        )
        previous = os.environ.get("OPENSSL_CONF")
        os.environ["OPENSSL_CONF"] = str(config)
        try:
            import ssl
            if not ssl.OPENSSL_VERSION.startswith("OpenSSL ") or ssl.OPENSSL_VERSION_INFO < (3, 5):
                raise RuntimeError("Kasumi probes need Python linked with OpenSSL 3.5 or newer")
            _check_suites(ssl.SSLContext(ssl.PROTOCOL_TLS_CLIENT))
            _profile = profile
        finally:
            if previous is None:
                del os.environ["OPENSSL_CONF"]
            else:
                os.environ["OPENSSL_CONF"] = previous


def _check_suites(context):
    # Refuse to proceed if an earlier OpenSSL initialization or an unsupported
    # library ignored the restricted profile.
    enabled = {c["name"] for c in context.get_ciphers() if c["protocol"] == "TLSv1.3"}
    if not enabled or not enabled.issubset(SUITES):
        raise RuntimeError("Kasumi probes require X25519MLKEM768 and 256-bit TLS 1.3 ciphers")


def configure(context):
    import ssl

    context.minimum_version = context.maximum_version = ssl.TLSVersion.TLSv1_3
    if _profile is None:
        raise RuntimeError("hybrid TLS probe was not initialized")
    if _profile == "external-server" and context.protocol != ssl.PROTOCOL_TLS_SERVER:
        raise RuntimeError("the external fixture profile is server-only")
    _check_suites(context)
    return context


def client(cafile):
    import ssl

    return configure(ssl.create_default_context(cafile=cafile))
