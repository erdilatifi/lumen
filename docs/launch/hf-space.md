# Hugging Face Space demo

**Prepared, not deployed.** The Space files are in [`deploy/hf-space/`](../../deploy/hf-space/).

## Decide first: cost

The Hugging Face [Spaces overview](https://huggingface.co/docs/hub/spaces-overview), read on `2026-12-07`, says that creating a Gradio or Docker Space needs a paid plan (PRO for a personal account). These files make a Docker Space, so they need that plan.

The same page allows free personal accounts a few Gradio Spaces on ZeroGPU. That route is not prepared here: the Linux wheel of `lumen-verify` needs a recent glibc (`manylinux_2_39`), and the Gradio base image was not checked against it.

## Files

| File | Role |
| --- | --- |
| `README.md` | Space card and settings |
| `Dockerfile` | Installs the packages and downloads the verifier model at build time |
| `app.py` | Gradio page: passages and answer in, one verdict per sentence out |
| `requirements.txt` | Pinned `gradio` and `lumen-verify` |

## Steps

1. Create an account at <https://huggingface.co/join> and subscribe to PRO.
2. At <https://huggingface.co/new-space>, choose a name, the Apache-2.0 licence, the Docker SDK with a blank template, the free CPU hardware and public visibility.
3. At <https://huggingface.co/settings/tokens>, create a token with write access to that Space. Use it as the password when git asks. Do not commit it.
4. From the repository root, in PowerShell, with your own names in place of `USER` and `SPACE`:

```powershell
git clone https://huggingface.co/spaces/USER/SPACE ..\lumen-space
```

```powershell
Copy-Item deploy\hf-space\* ..\lumen-space\ -Force
```

```powershell
git -C ..\lumen-space add -A
```

```powershell
git -C ..\lumen-space commit -m "add the lumen-verify demo"
```

```powershell
git -C ..\lumen-space push
```

5. Watch the build log on the Space page. When it is running, press the example and check that the first sentence is `supported` and the second `unsupported` (constructed example; [claim 72](../claims-ledger.md#claim-72)).

## Checked and not checked

- Checked: the function behind the page runs locally on Windows with the pinned packages and returns the two verdicts above.
- Not checked: the Docker image was not built, and nothing was run on Hugging Face. If the build fails, send the log to a session.
- The pinned `lumen-verify` release predates the scoring fix in [devlog M54](../devlog/M54.md), so some scores can differ from `main`. Raise the pin after the next release.
- Free hardware sleeps when unused and starts again on the next visit.
