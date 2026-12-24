# 0028. The desktop app is a Tauri window that runs `lumen serve`

Status: accepted (built 2026-12-23; installers are built and proven in CI, unsigned, and not yet part of a release)

## Context

Lumen is one program that serves the web app and is started from a terminal. A desktop app has to open like any application, must not leave a server running after it is closed or has crashed, and has to recover when the server stops. A trial on `trial/desktop` showed that a Tauri 2 window stays within the memory budget and builds on hosted machines.

## Decision

1. **Two processes.** The window starts the `lumen` program that lies next to it. The command line program stays the same, a crash in one process does not end the other, and the server still runs without a window.
2. **Its own Cargo workspace.** `desktop/` is not under `crates/`, so a normal build or test run does not build a window toolkit. `.github/workflows/desktop.yml` builds and tests it on Windows, Linux and macOS.
3. **`lumen serve --supervised`.** The server prints its address on standard output once it has bound the port, and stops when its standard input closes, within 5 seconds at the latest. The operating system closes that pipe when the window ends for any reason, so a killed window leaves no server, on every system and without system-specific code. A closing window waits 8 seconds, then kills the server.
4. **The port.** The window asks for the port it used last, so that what the web app keeps in the browser survives a restart, and for any free port when that one is taken. The server listens on 127.0.0.1.
5. **Restarts.** A server that stops by itself, or does not listen within 120 seconds, is started again up to 3 times. A server that ran for a minute gives the window 3 new tries. Before a restart the window leaves the stopped server's page for its own screen, so that the page asks nothing of a port another program could now take, and afterwards it opens the same path on the new server. After the last one the window says that Lumen cannot keep running and names the log file.
6. **One instance.** A second start brings the open window to the front (`tauri-plugin-single-instance`). Two servers on one data folder are never wanted.
7. **The page gets no desktop functions.** There is no capability file, so the web page cannot call into the window program. The window shows only the address and port its own running server reported, and its own screen; any other web address, such as another port on 127.0.0.1 or a link from a cited source, opens in the user's browser.
8. **A secret for each server start.** The window makes 32 random bytes each time it starts the server and writes them, as 64 hex characters, to the server's standard input (`lumen serve --secret-stdin`), so that other programs on the machine get `401`. The window hands the secret in memory to a page of that exact address and port. It does not wait for the last part of the page to load, and it offers the secret again, for up to 2 minutes, until the page says that it has it, and the web app sends it as a bearer token, ahead of any key saved in the browser. It is not written to disk, to an address or to a command line. A restarted server gets a new secret and the window reloads the page.
9. **Data and logs.** Data is in the application's local data folder, or in `LUMEN_DATA_DIR`. `desktop.log` and `server.log` keep the current run, and the run before is kept as `*.previous.log`.
10. **Packages.** `.github/workflows/desktop-packages.yml` builds a per-user Windows installer (NSIS), a `.deb` and an AppImage with the Tauri command line tool, and proves them on machines that did not build them. Each carries `lumen`, the web app, the pipeline configs and the licence texts, and the window starts the server among those files. The Windows installer needs no administrator, puts the Visual C++ runtime next to the programs, and its uninstaller keeps the data unless the person ticks the box. The settings that need built files are in `desktop/tauri.package*.json`, so a plain `cargo build` in `desktop/` needs none of them.
11. **A tray icon that is quiet.** Its menu opens and quits Lumen and holds the window's own settings, kept in `desktop-settings` in the data folder. By default closing the window still quits; "Keep running when the window is closed" hides it instead, but only while the icon can really be seen. On Linux that means that the AppIndicator library loads and that a `StatusNotifierWatcher` on the session bus reports a host; the window asks once at the start and again when the bus signals a change. Without a visible icon, closing quits as usual, because the menu that quits Lumen would be out of reach. A start in the background is then minimised instead of hidden. When the host goes away while the window is hidden, the window comes back minimised, and it hides again when the host returns and nobody has used the window since. After an accepted update Lumen opens its window again and adds no file a second time, whatever it was started with. On macOS a click on the Dock icon also brings a hidden window back. Starting with the computer and the entry under "Open with" (Windows and Linux) are off until chosen, and are written for the current user only; an AppImage writes the path of its own file, not of its temporary mount. A setting that cannot be saved keeps its old value in the menu. A file opened with Lumen goes into the collection `opened-files`. Notices tell when documents are ready, when adding them failed, and when Lumen stopped working, unless the window is in front.
12. **What wakes up while idle.** The window asks its server for jobs every 30 seconds, every 5 seconds while a job runs, and never when both job notices are off or no server runs. It looks whether the server process still lives every 5 seconds; the end of the server's output tells it at once. Everything else waits for an event.

## Alternatives

- **The server inside the window process.** One program, but a crash in a model library closes the window, and there is nothing left to restart it or to explain.
- **A system job object or a parent-death signal.** Needs different unsafe code on each system, and kills the server without letting it finish requests.
- **A tray program that opens the user's browser.** The fallback of the trial. Not needed.
- **A stop request over HTTP.** Another local program could send it, and it does not help when the window is killed.

## Consequences

- The server must keep standard input open to stay up in supervised mode. The secret for each start is written to the same pipe, which then stays open.
- The window adds the dependencies `tauri` (with its `tray-icon` feature), `tauri-build`, `tauri-plugin-single-instance` and `tauri-plugin-notification`, and on Linux `gio` and `libloading`, locked in `desktop/Cargo.lock`. Their licence texts ship in every package and the crates are listed on the third-party page.
- The packages are not signed, so Windows warns before the installer runs. Signing is needed before a public release.
- A restart of the server reloads the page, so text that was typed and not yet sent is lost.
