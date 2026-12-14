import subprocess
import sys

from lumen_verify._sidecar import LumenNotFound, binary


def main() -> int:
    try:
        command = binary()
    except LumenNotFound as error:
        print(f"lumen-verify: {error}", file=sys.stderr)
        return 127
    return subprocess.call([command, *sys.argv[1:]])


if __name__ == "__main__":
    sys.exit(main())
