# 0030. Keys of connections live in the keychain of the computer

Status: accepted (built 2026-12-23)

## Context

A connection to a model provider needs a key. `lumen.db` is copied before upgrades and into backups. A key in the database, or in a file next to it, would travel with every copy.

## Decision

1. **The keychain holds the key.** Keys are saved in the Windows Credential Manager, the macOS keychain or the Secret Service on Linux.
2. **The database holds a random name.** `connections.secret_ref` (migration `0024_connections.sql`) is `lumen-secret-` and a new id. It says nothing about the key, and it is left out when a connection is sent as JSON.
3. **Memory only when there is no keychain.** When the keychain cannot be opened or refuses to save, the key stays in memory until Lumen closes, and `SecretPlace::notice` gives the text that tells the user. A key saved in the keychain earlier cannot be read or removed then, and both answer with an error.
4. **Never a file.** There is no setting that writes a key to disk.
5. **A key that is too long is refused.** Windows keeps at most 2560 bytes per entry. Such a key is an invalid input with its own message. It is not kept in memory, because the keychain works and trying again later would not help.
6. **A key does not print.** `Secret` shows `Secret(hidden)` in logs, cannot be turned into JSON, and clears its memory when it is dropped. The address of a connection is refused when it has a user name, a password, a query or a fragment, because a key could hide there.

## Why these crates

- `keyring-core` is one interface for all three systems, with one crate per system: `windows-native-keyring-store`, `apple-native-keyring-store` and `zbus-secret-service-keyring-store`. Each is built only on its own system.
- The Linux crate speaks D-Bus in Rust, so Lumen needs no `libdbus` to build or to start. It encrypts the key on its way to the Secret Service. Version 2 is used because version 1 needs three crates that are reported as unmaintained.
- `zeroize` clears the memory of a key.

## Alternatives

- **An encrypted file.** The key to that file would need a safe place too, which is the same problem again.
- **Environment variables or `.env` only.** They stay for servers, but a desktop user cannot be asked to edit a file, and `.env` is plain text.
- **Refuse to save without a keychain.** Then Lumen could not use a provider at all on such a computer. Keeping the key until Lumen closes works, and the user is told.

## Consequences

- A backup or a copy of the data folder holds no key of a connection. After a move to another computer the keys have to be entered again.
- Text that a caller puts in the label, the provider, the path of the address or the capabilities of a connection is stored as it is. The connection routes refuse text that contains the key.
- The keys and sign-ins of tool servers are kept in the same way (ADR 0037).
- `Cargo.lock` has 32 more packages, most of them for D-Bus on Linux.

## Not tested

- Saving, reading and removing a key on Windows and macOS. That code was only type-checked. On Linux it was run once with `gnome-keyring`; the test is ignored by default because it writes to the real keychain.
- The limit of 2560 bytes on a real Windows computer. The test uses a stub that answers as the Windows crate does.
- Two processes that replace the key of one connection at the same time.
