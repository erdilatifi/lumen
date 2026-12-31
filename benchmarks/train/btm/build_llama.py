import shutil

import llama


def main() -> None:
    llama.build()
    out = llama.OUT / "llama-bin"
    shutil.copytree(llama.BINARIES, out)
    (out / "commit.txt").write_text(llama.LLAMA_COMMIT, encoding="utf-8")
    print("DONE", sorted(p.name for p in out.iterdir()), flush=True)


if __name__ == "__main__":
    main()
