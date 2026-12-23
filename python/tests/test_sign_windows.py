import os
import subprocess
import sys
from pathlib import Path

import pytest

pytestmark = pytest.mark.skipif(sys.platform != "win32", reason="Authenticode needs Windows")

SCRIPT = Path(__file__).resolve().parents[2] / "deploy" / "release" / "sign_windows.ps1"

PROGRAM = """
Add-Type -OutputType ConsoleApplication -OutputAssembly $env:PROGRAM `
    -TypeDefinition 'public class P { public static void Main() {} }'
"""

CERTIFICATE = """
$key = [System.Security.Cryptography.RSA]::Create(2048)
$namespace = 'System.Security.Cryptography.X509Certificates'
$request = New-Object "$namespace.CertificateRequest" -ArgumentList 'CN=Lumen test signing', $key,
    ([System.Security.Cryptography.HashAlgorithmName]::SHA256),
    ([System.Security.Cryptography.RSASignaturePadding]::Pkcs1)
$usages = New-Object System.Security.Cryptography.OidCollection
$null = $usages.Add((New-Object System.Security.Cryptography.Oid '1.3.6.1.5.5.7.3.3'))
$request.CertificateExtensions.Add(
    (New-Object "$namespace.X509EnhancedKeyUsageExtension" -ArgumentList $usages, $false))
$certificate = $request.CreateSelfSigned(
    [DateTimeOffset]::Now.AddDays(-1), [DateTimeOffset]::Now.AddDays(1))
[Convert]::ToBase64String($certificate.Export('Pfx', 'test'))
"""

SIGNATURE = """
$signature = Get-AuthenticodeSignature -FilePath $env:PROGRAM
"$($signature.Status) $($signature.SignerCertificate.Subject)"
"""


def powershell(*arguments: str, **extra: str) -> subprocess.CompletedProcess[str]:
    env = {
        name: value
        for name, value in os.environ.items()
        if name.upper() != "PSMODULEPATH" and not name.upper().startswith("WINDOWS_SIGN_")
    }
    return subprocess.run(
        ["powershell", "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", *arguments],
        env={**env, **extra},
        capture_output=True,
        text=True,
        check=False,
    )


def output(command: str, **extra: str) -> str:
    result = powershell("-Command", command, **extra)
    assert result.returncode == 0, result.stderr
    return result.stdout.strip()


@pytest.fixture(scope="module")
def pfx() -> str:
    return output(CERTIFICATE)


@pytest.fixture
def program(tmp_path: Path) -> Path:
    path = tmp_path / "program.exe"
    output(PROGRAM, PROGRAM=str(path))
    return path


def sign(program: Path, version: str, published: str, **secrets: str) -> subprocess.CompletedProcess[str]:
    arguments = ["-File", str(SCRIPT), "-Path", str(program), "-Version", version, "-Published", published]
    return powershell(*arguments, **secrets)


def signature(program: Path) -> str:
    return output(SIGNATURE, PROGRAM=str(program))


@pytest.mark.parametrize(
    ("version", "published"),
    [("dry-run-abc1234", "false"), ("v1.2.0-preview.1", "true"), ("v1.2.0", "true")],
)
def test_a_build_goes_out_unsigned_without_a_certificate(program: Path, version: str, published: str) -> None:
    before = program.read_bytes()
    result = sign(program, version, published)
    assert result.returncode == 0, result.stdout + result.stderr
    assert "unsigned, Windows will warn about an unknown publisher" in result.stdout
    assert program.read_bytes() == before


@pytest.mark.parametrize(
    ("version", "published"),
    [("dry-run-abc1234", "false"), ("v1.2.0-preview.1", "true"), ("v1.2.0", "false")],
)
def test_a_test_build_is_signed_with_the_given_certificate(
    program: Path, pfx: str, version: str, published: str
) -> None:
    result = sign(program, version, published, WINDOWS_SIGN_PFX=pfx, WINDOWS_SIGN_PASSWORD="test")
    assert result.returncode == 0, result.stdout + result.stderr
    assert "signed test build" in result.stdout
    assert signature(program).endswith("CN=Lumen test signing")


def test_a_stable_build_is_refused_with_an_untrusted_certificate(program: Path, pfx: str) -> None:
    before = program.read_bytes()
    result = sign(program, "v1.2.0", "true", WINDOWS_SIGN_PFX=pfx, WINDOWS_SIGN_PASSWORD="test")
    assert result.returncode == 1
    assert "not trusted" in result.stdout
    assert program.read_bytes() == before


def test_a_certificate_that_cannot_be_opened_fails_the_build(program: Path, pfx: str) -> None:
    result = sign(program, "dry-run-abc1234", "false", WINDOWS_SIGN_PFX=pfx, WINDOWS_SIGN_PASSWORD="wrong")
    assert result.returncode == 1
    assert "could not be opened" in result.stdout
    assert signature(program).startswith("NotSigned")


def test_a_program_that_cannot_be_signed_fails_the_build(tmp_path: Path, pfx: str) -> None:
    broken = tmp_path / "broken.exe"
    broken.write_bytes(b"not a program")
    result = sign(broken, "dry-run-abc1234", "false", WINDOWS_SIGN_PFX=pfx, WINDOWS_SIGN_PASSWORD="test")
    assert result.returncode != 0
    assert "signed test build" not in result.stdout
