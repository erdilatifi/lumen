# 0029. Updates are described by a signed `latest.json`

Status: accepted (updater built 2026-12-23; off in every build until an update key is set)

## Context

A desktop app has to tell the person about a new version and install it without harming the one that works. The download may break, the disk may be full, the computer may be offline, and whoever serves the file must not be able to choose what runs. People without the window need the same from the command line.

## Decision

1. **One description, one signature.** `latest.json` lists the version, channel, notes, whether it fixes a security problem, the lowest version that can update to it directly, and one file per platform and kind with its name, address, size and SHA-256. `latest.json.sig` is the 64-byte Ed25519 signature of the exact bytes of `latest.json`. It covers every hash, so the files need no signature of their own.

   ```json
   {
     "version": "0.2.0",
     "date": "2027-01-15",
     "channel": "stable",
     "notes": "Plain words about what changed.",
     "security": false,
     "minimum_version": "0.1.2",
     "database": 7,
     "files": [
       {
         "platform": "windows-x86_64",
         "kind": "nsis",
         "name": "Lumen_0.2.0_x64-setup.exe",
         "url": "https://github.com/erdilatifi/lumen/releases/download/v0.2.0/Lumen_0.2.0_x64-setup.exe",
         "sha256": "…",
         "size": 12345678
       }
     ]
   }
   ```

   `platform` is `<system>-<processor>` as Rust names them. `kind` is `nsis`, `appimage`, `deb` or `archive` (the command line release package). Fields a version does not know, such as `date` and `database`, are ignored.

2. **The key is a build setting.** `LUMEN_UPDATE_KEY` holds the public key as 64 hexadecimal characters and is compiled into `lumen` and the window. Unset or empty, the updater is off: `lumen update` says so and the window has no Updates menu. `LUMEN_UPDATE_URL` replaces the address of `latest.json`, which is otherwise the latest GitHub release, or the release tagged `preview` for the preview channel. In the workflows both come from repository variables. The private key is the owner's and is never in the repository; tests make their own.
3. **The logic is in `lumen`.** `lumen update` has `--check`, `--download`, `--apply`, `--skip <version>`, `--later`, `--channel` and `--file`. The window runs the `lumen` next to it and reads its JSON, so there is one implementation of the checks. The web page still gets no desktop functions.
4. **Refusals.** A wrong signature, another channel, a version that is not newer, or a running version below `minimum_version` installs nothing. The file name must be a plain name. When the address of `latest.json` is `https`, no request, redirect included, goes out unencrypted; a redirect to another host is followed, because the signature and the hash decide what is installed.
5. **Downloads continue.** A download is written to `updates/<hash>.part` in the data folder and continued with an HTTP range request. It gets its real name only when size and hash match; a file that does not match is deleted. Free disk space is checked before the download. An `updates` folder that is a link is refused and links inside it are removed, because the data folder may have come with someone else's files.
6. **From a file.** A computer without internet uses `latest.json`, `latest.json.sig` and the file they name, in one folder. The same checks apply.
7. **Installing.**
   - Windows and AppImage: the window stops the server, saves a copy and hands over to a guard (point 10).
   - Windows: a one-time entry in the current user's `RunOnce` key starts the guard at the next sign-in, and is removed when the update has ended. It is written before the installer runs; without it nothing is installed. The guard then runs the installer in update mode, which replaces the program. The file is hashed again right before and kept open so that it cannot be changed while the installer runs.
   - AppImage: the new file is copied next to the old one as `<name>.new-version`, the copy is hashed, and its first start runs from there. It is renamed over the old one only after the check has passed. `APPIMAGE` counts only when the running program lies in `APPDIR`, so an AppImage that started Lumen is not overwritten.
   - `.deb`: installing needs administrator rights, so the window shows where the checked file is.
   - Command line release package: `--apply` copies the package next to the install, hashes the copy, unpacks it there, moves the old entries into `.update-previous` and the new ones into place, and moves the old ones back when that fails. A file that cannot be moved back does not stop the others; it is named together with the folder. `.update-previous` is deleted by the next update only when it is empty or carries the mark of a finished update, so it never takes the only copy of an installed file with it. A folder that was not installed from a release package, such as the Python wheel, is left alone.
8. **The person decides.** The window asks at start and from the menu: install, skip this version, or remind in a day. A start check that cannot reach the server says nothing. Nothing installs by itself.
9. **What a check sends.** Two requests for `latest.json` and its signature, with the version, system and channel in the user agent, and nothing about the person.

10. **Going back.** `data-before-update` next to the data folder holds a copy of the data, the old program and `state.json`. A guard, which is a copy of the old program, does the work, so a new version that cannot even start is undone too.

    | Step in `state.json` | What happens | When the power goes here, the next start |
    | --- | --- | --- |
    | none | the copy is written to `data-before-update.new` and renamed when it is complete | throws the unfinished copy away |
    | `prepared` | the guard runs the installer, or puts the new AppImage file next to the old one | returns to the old program and data |
    | `trying` | the guard starts the new version, which migrates the data | tries the new version again |
    | `paused` | the person closed the new version before the check ended | tries the new version again |
    | `kept` | the check passed: the page took the start secret and the server answered a signed-in request; a new AppImage file takes the place of the old one | puts the new file in its place if that is still missing, and is a normal start |
    | `returning` | the old program is put back, the data is moved to `newer-data`, the copy is moved into place | finishes going back |
    | `returned` | the old version starts and says what happened | is a normal start |

    A version that fails its first start gets no second try. If the server ends, does not listen within 15 minutes, listens but does not answer within 3 minutes, or the program ends, the guard goes back without asking, and the version is not offered again. A start that was cut off, by a lost power supply or by closing the window, is repeated, but the new version is started 3 times at most; the next start then goes back. So Lumen never updates and goes back in a circle. From `kept` on nothing is automatic. A file named `undecided` is deleted when the check passes, which works on a full disk, so work done in the new version is never undone by mistake.

    A power cut in the first start of a version that cannot start at all leaves nothing to look for. With an AppImage the file the person opens is still the old version, which starts the guard. On Windows the installer has already replaced the program, so the `RunOnce` entry starts the guard when the person signs in.

    Settings then shows "Go back", and so does the screen that says that Lumen cannot keep running. The window says that later work is not in the copy, saves everything with `lumen backup` into a folder the person chooses, and asks once more. When that backup fails, the window says so and offers to go back all the same, because the newer data is kept in `newer-data`. The page only opens an address that the window intercepts; it gets no desktop function.

    Every move is a rename on one disk and nothing in the data folder is deleted. Logs, `updates`, `backups` and `models` in the data folder stay where they are and are not copied. The copy stays until the next update.

## Signing a release

Run on a computer that holds the private key:

```sh
openssl genpkey -algorithm ed25519 -out update-key.pem
openssl pkey -in update-key.pem -pubout -outform DER | tail -c 32 | xxd -p -c 32
openssl pkeyutl -sign -rawin -inkey update-key.pem -in latest.json -out latest.json.sig
```

The first line is done once, the second prints the value of `LUMEN_UPDATE_KEY`, the third signs each release. Keep two offline copies of `update-key.pem` and test that one of them signs.

## Alternatives

- **The Tauri updater plugin.** Covers the window only, and its download does not continue.
- **A signature per file.** A signed old file could then be offered as new; the signed description binds version, name and hash together.

## Consequences

- A build that loses the key cannot be updated; the person installs the next version by hand.
- Whoever controls the server can keep an older signed description in place, so a newer version is not offered. It can offer an older signed release that is still newer than the installed one; it can never offer one that is not newer. Closing that gap needs an expiry date in the description.
- The copy needs as much free disk space as the data and the program. Without it the update is not installed.
- When the power goes during `trying` and the new program cannot start at all, nothing can start the guard. The person starts the old program in `data-before-update/program`, which finishes going back.
- An installer cut off half way on Windows can leave no program that starts. The same applies.
- The guard sees a Lumen that the window started and any running job. It does not see an idle `lumen serve` on the same data folder that was started by hand.
- `.deb` packages are installed by the person, so they have no copy and no way back.
- A data folder that is the top of a disk of its own cannot be exchanged by renaming, so the update is refused there.
- After going back on Windows the list of installed programs still shows the newer version number until the next update.
- No workflow writes or signs `latest.json` yet.
- `lumen` gains the direct dependencies `reqwest`, `ring`, `hex`, `fs4` and `semver`, and the window `tauri-plugin-dialog`, `sha2` and `hex`.
