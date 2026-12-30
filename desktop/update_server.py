import argparse
import base64
import hashlib
import http.server
import json
import shutil
import subprocess
import tempfile
import threading
from pathlib import Path

PORT = 17843
ADDRESS = f"http://127.0.0.1:{PORT}"
PRIVATE_KEY_START = bytes.fromhex("302e020100300506032b657004220420")


def openssl(*arguments: str | Path) -> bytes:
    return subprocess.run(["openssl", *arguments], check=True, capture_output=True).stdout


class Signer:
    def __init__(self, folder: Path, seed: str) -> None:
        self.key = folder / "journey-key.pem"
        encoded = base64.b64encode(PRIVATE_KEY_START + hashlib.sha256(seed.encode()).digest()).decode()
        self.key.write_text(f"-----BEGIN PRIVATE KEY-----\n{encoded}\n-----END PRIVATE KEY-----\n")

    def public(self) -> str:
        return openssl("pkey", "-in", self.key, "-pubout", "-outform", "DER")[-32:].hex()

    def sign(self, file: Path) -> bytes:
        return openssl("pkeyutl", "-sign", "-rawin", "-inkey", self.key, "-in", file)


class Updates:
    def __init__(self, folder: Path, seed: str, platform: str, kind: str) -> None:
        self.folder = folder
        self.signer = Signer(folder.parent, seed)
        self.platform = platform
        self.kind = kind

        class Files(http.server.SimpleHTTPRequestHandler):
            def __init__(self, *given) -> None:
                super().__init__(*given, directory=str(folder))

            def log_message(self, *_) -> None:
                pass

        self.server = http.server.ThreadingHTTPServer(("127.0.0.1", PORT), Files)
        threading.Thread(target=self.server.serve_forever, daemon=True).start()

    def offer(self, version: str, package: Path) -> None:
        served = self.folder / package.name
        shutil.copy(package, served)
        with served.open("rb") as opened:
            digest = hashlib.file_digest(opened, "sha256").hexdigest()
        file = {
            "platform": self.platform,
            "kind": self.kind,
            "name": served.name,
            "url": f"{ADDRESS}/{served.name}",
            "sha256": digest,
            "size": served.stat().st_size,
        }
        manifest = self.folder / "latest.json"
        manifest.write_text(json.dumps({"version": version, "channel": "stable", "notes": "Journey", "files": [file]}))
        Path(f"{manifest}.sig").write_bytes(self.signer.sign(manifest))


def main() -> None:
    parser = argparse.ArgumentParser(description="Print the public key that belongs to a seed")
    parser.add_argument("seed")
    with tempfile.TemporaryDirectory() as folder:
        print(Signer(Path(folder), parser.parse_args().seed).public())


if __name__ == "__main__":
    main()
