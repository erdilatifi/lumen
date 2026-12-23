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
   - Windows: the window stops the server and runs the installer in update mode, which replaces the program and opens it again. The file is hashed again after the person agrees and kept open so that it cannot be changed until the installer has started.
   - AppImage: the new file is copied next to the old one, the copy is hashed, and it is renamed over the old one. `APPIMAGE` counts only when the running program lies in `APPDIR`, so an AppImage that started Lumen is not overwritten.
   - `.deb`: installing needs administrator rights, so the window shows where the checked file is.
   - Command line release package: `--apply` copies the package next to the install, hashes the copy, unpacks it there, moves the old entries into `.update-previous` and the new ones into place, and moves the old ones back when that fails. A file that cannot be moved back does not stop the others; it is named together with the folder. `.update-previous` is deleted by the next update only when it is empty or carries the mark of a finished update, so it never takes the only copy of an installed file with it. A folder that was not installed from a release package, such as the Python wheel, is left alone.
8. **The person decides.** The window asks at start and from the menu: install, skip this version, or remind in a day. A start check that cannot reach the server says nothing. Nothing installs by itself.
9. **What a check sends.** Two requests for `latest.json` and its signature, with the version, system and channel in the user agent, and nothing about the person.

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
- Going back after a failed start, and the copy of the data before an update, are not part of this decision.
- No workflow writes or signs `latest.json` yet.
- `lumen` gains the direct dependencies `reqwest`, `ring`, `hex`, `fs4` and `semver`, and the window `tauri-plugin-dialog`, `sha2` and `hex`.
