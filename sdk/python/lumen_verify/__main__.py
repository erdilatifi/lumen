import subprocess
import sys

from lumen_verify._sidecar import binary


def main() -> int:
    return subprocess.call([binary(), *sys.argv[1:]])


if __name__ == "__main__":
    sys.exit(main())
