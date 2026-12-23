"""TLS policy for isolated Kasumi smoke probes and their loopback fixtures."""
import os
from pathlib import Path
import sys
import tempfile

GROUP = "X25519MLKEM768"
SUITES = ("TLS_AES_256_GCM_SHA384", "TLS_CHACHA20_POLY1305_SHA256")
_initialized = False


def initialize():
    """Call at probe startup, before hashlib or ssl initializes OpenSSL."""
    global _initialized
    if _initialized or sys.version_info >= (3, 15):
        return  # These versions can set groups directly on each SSLContext.
    if "_hashlib" in sys.modules or "_ssl" in sys.modules:
        raise RuntimeError("start the hybrid TLS probe in a fresh Python process with -I -B -S")
    # Older CPython exposes no client group selector. Use OpenSSL's documented
    # system_default for this dedicated process only. Keep child environments
    # and the machine's OpenSSL files unchanged.
    with tempfile.TemporaryDirectory(prefix="kasumi-tls-") as directory:
        config = Path(directory) / "openssl.cnf"
        config.write_text(
            "config_diagnostics = 1\nopenssl_conf = init\n"
            "[init]\nssl_conf = ssl\n[ssl]\nsystem_default = probe\n"
            f"[probe]\nGroups = {GROUP}\nCiphersuites = {':'.join(SUITES)}\n",
            encoding="ascii",
        )
        previous = os.environ.get("OPENSSL_CONF")
        os.environ["OPENSSL_CONF"] = str(config)
        try:
            import ssl
            if not ssl.OPENSSL_VERSION.startswith("OpenSSL ") or ssl.OPENSSL_VERSION_INFO < (3, 5):
                raise RuntimeError("Kasumi probes need Python linked with OpenSSL 3.5 or newer")
            _check_suites(ssl.SSLContext(ssl.PROTOCOL_TLS_CLIENT))
            _initialized = True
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
    if hasattr(context, "set_groups"):
        context.set_groups(GROUP)
        context.set_ciphersuites(":".join(SUITES))
    elif not _initialized:
        raise RuntimeError("hybrid TLS probe was not initialized")
    _check_suites(context)
    return context


def client(cafile):
    import ssl

    return configure(ssl.create_default_context(cafile=cafile))
