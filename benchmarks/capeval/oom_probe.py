import subprocess
import sys

SIZE = 7 * 1024**3


def main() -> int:
    child = subprocess.run([sys.executable, "-c", f"bytearray(b'\\x01') * {SIZE}"], check=False)
    print(f"oom-probe child exit {child.returncode}", flush=True)
    return 0 if child.returncode == -9 else 1


if __name__ == "__main__":
    sys.exit(main())
