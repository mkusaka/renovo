"""Exercise the public CI log boundary with noisy stand-ins, no builds or containers."""
from pathlib import Path
import platform
import subprocess
import tempfile
import unittest


@unittest.skipUnless(platform.system() == "Linux" and platform.machine() == "x86_64",
                     "paired OCI targets Linux x86-64")
class PairedOciLog(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.scratch = self.root / "private scratch"
        self.scratch.mkdir()

        def tool(name, body):
            path = self.root / name
            path.write_text("#!/bin/bash\nset -eu\necho private-marker >&2\n" + body)
            path.chmod(0o700)

        tool("rustc", r"""
echo "$TMPDIR"
for out; do :; done
case "$out" in
    */test) [[ $CASE != test-compile ]] || exit 1 ;;
    */adapter) [[ $CASE != compile ]] || exit 1 ;;
    *) exit 1 ;;
esac
cat > "$out" <<'END'
#!/bin/bash
echo private-marker
echo "$TMPDIR" >&2
[[ $CASE != test ]]
END
chmod 700 "$out"
""")
        tool("env", r"""
[[ $1 == -i && $2 == PATH=/usr/bin:/bin && $3 == LC_ALL=C && $4 == ldd ]]
case "$CASE" in
    ldd) exit 1 ;;
    missing) echo 'private-marker => not found' ;;
    path) echo 'private-marker => /other/private-marker' ;;
    *) echo 'linux-vdso.so.1' ;;
esac
""")
        tool("podman", r"""
echo private-marker
[[ $* == "build --quiet --pull=never --network=none --iidfile="* ]]
for arg; do
    case "$arg" in --iidfile=*) path=${arg#--iidfile=} ;; esac
done
if [[ $CASE == tls ]]; then
    root=${!#}/root
    [[ -x $root/usr/bin/openssl && -x $root/usr/bin/curl ]]
    [[ $(readlink "$root/etc/ssl/certs/ca-certificates.crt") == /tmp/cert.pem ]]
    [[ ! -e $root/tmp/cert.pem && ! -e $root/tmp/key.pem ]]
else
    [[ ! -e ${!#}/root/usr/bin/openssl ]]
fi
case "$CASE" in
    build) exit 1 ;;
    absent) exit 0 ;;
    extra) printf '%s\nprivate-marker\n' "$ID" > "$path" ;;
    nul) printf '%s\0private-marker' "$ID" > "$path" ;;
    invalid) printf 'private-marker' > "$path" ;;
    plain) printf '%s' "$ID" > "$path" ;;
    *) printf 'sha256:%s\n' "$ID" > "$path" ;;
esac
""")

    def invoke(self, case, *options):
        script = Path(__file__).with_name("paired_oci.sh").resolve()
        env = dict(PATH=f"{self.root}:/usr/bin:/bin", TMPDIR=str(self.scratch), CASE=case, ID="a"*64)
        cli = self.root / ("private-marker" if case == "input" else "rustc")
        try:
            process = subprocess.run(["/bin/bash", script, cli, *options], env=env, cwd=self.root,
                                     stdin=subprocess.DEVNULL, capture_output=True, timeout=30)
        except (OSError, subprocess.TimeoutExpired):
            raise AssertionError("Could not finish paired OCI log check") from None
        self.assertFalse(any(self.scratch.iterdir()))
        return process

    def test_only_checked_image_id_survives_noisy_success(self):
        for mode in ("normal", "plain"):
            with self.subTest(mode=mode):
                proc = self.invoke(mode)
                self.assertEqual(proc.returncode, 0)
                self.assertFalse(proc.stderr)
                self.assertTrue(proc.stdout == b"sha256:" + b"a"*64 + b"\n")

    @unittest.skipUnless(all(Path("/usr/bin", name).is_file() for name in ("curl", "openssl")),
                         "system TLS tools")
    def test_separate_broker_image_has_no_baked_in_key_or_root(self):
        proc = self.invoke("tls", "--tls-broker")
        self.assertEqual(proc.returncode, 0)
        self.assertFalse(proc.stderr)
        self.assertTrue(proc.stdout == b"sha256:" + b"a"*64 + b"\n")
        proc = self.invoke("normal", "--other")
        self.assertEqual(proc.returncode, 2)
        self.assertFalse(proc.stdout)

    def test_failed_stage_does_not_relay_command_diagnostics(self):
        cases = {"input": "input validation", "test-compile": "test compilation",
                 "test": "adapter tests", "compile": "adapter compilation",
                 "ldd": "library inspection", "missing": "library resolution",
                 "path": "library path validation", "build": "image build",
                 **dict.fromkeys(["absent", "extra", "nul", "invalid"], "image ID validation")}
        for mode, stage in cases.items():
            with self.subTest(mode=mode):
                proc = self.invoke(mode)
                self.assertEqual(proc.returncode, 2 if mode == "input" else 1)
                self.assertFalse(proc.stdout)
                self.assertTrue(proc.stderr == f"Paired OCI probe failed during {stage}\n".encode())


if __name__ == "__main__":
    unittest.main()
