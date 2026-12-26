"""The probe TLS profile must refuse a server that Kasumi's own clients refuse."""
import os
from pathlib import Path
import shutil
import ssl
import subprocess
import sys
import tempfile
import unittest

import probe_tls

SCRIPTS = str(Path(probe_tls.__file__).resolve().parent)
# Isolated interpreters start before hashlib or ssl has initialized OpenSSL.
PYTHON = (sys.executable, "-I", "-B", "-S", "-c")
PREFIX = f"import sys; sys.path.insert(0, {SCRIPTS!r}); import probe_tls\n"

# The server knows nothing about the probe profile. Its OpenSSL configuration
# alone decides which groups and suites it accepts.
SERVER = """
import socket, ssl, sys
context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
context.minimum_version = ssl.TLSVersion.TLSv1_3
context.load_cert_chain(sys.argv[1], sys.argv[2])
with socket.create_server(("127.0.0.1", 0)) as listener:
    listener.settimeout(60)
    print(listener.getsockname()[1], flush=True)
    peer, _ = listener.accept()
    peer.settimeout(60)
    try:
        with context.wrap_socket(peer, server_side=True) as stream:
            print("accepted", stream.cipher()[0], stream.recv(1).decode())
    except ssl.SSLError as error:
        print("refused", error.reason)
"""
CLIENT = PREFIX + """
probe_tls.initialize()
import socket, ssl
context = probe_tls.client(sys.argv[1])
with socket.create_connection(("127.0.0.1", int(sys.argv[2])), timeout=60) as tcp:
    try:
        with context.wrap_socket(tcp, server_hostname=sys.argv[3]) as stream:
            stream.sendall(b"k")
            print("accepted", stream.cipher()[0])
    except ssl.SSLCertVerificationError as error:
        print("untrusted", error.verify_message)
    except ssl.SSLError as error:
        print("refused", error.reason)
"""


@unittest.skipUnless(shutil.which("openssl"), "the TLS probe needs a generated identity")
@unittest.skipUnless(ssl.OPENSSL_VERSION_INFO >= (3, 5), "hybrid key exchange needs OpenSSL 3.5")
class ProbePolicyTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory(prefix="kasumi-probe-tls-")
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name)
        self.certificate, self.key = self.root / "leaf.pem", self.root / "key.pem"
        self.issue("ML-DSA-65")

    def issue(self, algorithm):
        subprocess.run(["openssl", "req", "-x509", "-newkey", algorithm, "-nodes", "-days", "2",
                        "-keyout", str(self.key), "-out", str(self.certificate), "-subj", "/CN=localhost",
                        "-addext", "subjectAltName=DNS:localhost"], check=True, capture_output=True)

    def exchange(self, groups, suites, name="localhost"):
        """Connect the real probe client to a server restricted by OpenSSL alone."""
        config = self.root / "server.cnf"
        config.write_text("config_diagnostics = 1\nopenssl_conf = init\n[init]\nssl_conf = ssl\n"
                          "[ssl]\nsystem_default = server\n"
                          f"[server]\nGroups = {groups}\nCiphersuites = {suites}\n")
        server = subprocess.Popen([*PYTHON, SERVER, str(self.certificate), str(self.key)],
                                  stdout=subprocess.PIPE, text=True,
                                  env={**os.environ, "OPENSSL_CONF": str(config)})
        try:
            port = server.stdout.readline().strip()
            client = subprocess.run([*PYTHON, CLIENT, str(self.certificate), port, name],
                                    capture_output=True, text=True, timeout=120)
            self.assertEqual(client.returncode, 0, client.stderr)
            observed, _ = server.communicate(timeout=120)
        finally:
            if server.poll() is None:
                server.kill()
            server.wait()
            server.stdout.close()
        return client.stdout.split(), observed.split()

    def test_both_permitted_suites_connect_with_the_hybrid_group(self):
        for suite in probe_tls.SUITES:
            with self.subTest(suite=suite):
                client, server = self.exchange(probe_tls.GROUP, suite)
                self.assertEqual(client, ["accepted", suite])
                self.assertEqual(server, ["accepted", suite, "k"])

    def test_classical_groups_and_128_bit_suites_are_refused(self):
        suites = ":".join(probe_tls.SUITES)
        for groups, offered in (("X25519", suites), ("P-256:P-384", suites),
                                (probe_tls.GROUP, "TLS_AES_128_GCM_SHA256")):
            with self.subTest(groups=groups, suites=offered):
                client, server = self.exchange(groups, offered)
                self.assertEqual(client[0], "refused", client)
                self.assertEqual(server[0], "refused", server)

    def test_the_profile_keeps_certificate_and_hostname_verification(self):
        client, server = self.exchange(probe_tls.GROUP, probe_tls.SUITES[0], name="other.example")
        self.assertEqual(client[0], "untrusted", client)
        self.assertIn("other.example", " ".join(client))
        self.assertNotIn("k", server)

    def run_isolated(self, body, **environment):
        return subprocess.run([*PYTHON, PREFIX + body], capture_output=True, text=True, timeout=120,
                              env={**os.environ, **environment})

    def test_initialization_restores_the_callers_openssl_configuration(self):
        result = self.run_isolated(
            "import os\nprobe_tls.initialize()\nprint(os.environ['OPENSSL_CONF'])\n",
            OPENSSL_CONF="/caller/openssl.cnf")
        self.assertEqual((result.returncode, result.stdout), (0, "/caller/openssl.cnf\n"), result.stderr)

    def test_classical_certificate_refused_even_with_hybrid_exchange(self):
        self.issue("rsa:2048")
        client, server = self.exchange(probe_tls.GROUP, probe_tls.SUITES[0])
        self.assertEqual(client[0], "refused", client)
        self.assertEqual(server[0], "refused", server)

    def test_external_fixture_cannot_be_used_as_a_client(self):
        result = self.run_isolated("probe_tls.initialize(external_fixture=True)\n"
                                   "import ssl\nprobe_tls.configure(ssl.create_default_context())\n")
        self.assertEqual(result.returncode, 1)
        self.assertIn("server-only", result.stderr)

    def test_a_process_that_already_loaded_openssl_cannot_start_a_probe(self):
        for body, expected in (("import hashlib, _hashlib\nprobe_tls.initialize()\n", "fresh Python process"),
                               ("import ssl\nprobe_tls.configure(ssl.create_default_context())\n",
                                "was not initialized")):
            with self.subTest(body=body):
                result = self.run_isolated(body)
                self.assertEqual(result.returncode, 1)
                self.assertIn(expected, result.stderr)


if __name__ == "__main__":
    unittest.main()
