#!/bin/sh
set -eu
kind="$1"
export DEBIAN_FRONTEND=noninteractive
apt-get update -qq
apt-get install -y -qq --no-install-recommends xvfb xauth dbus dbus-x11 python3 procps >/dev/null
useradd -m tester
work=/home/tester/work
mkdir "$work"
cp /source/desktop/proof.py "$work/"

as_tester() {
    su tester -c "cd $work && $1"
}

start_and_prove() {
    chown -R tester "$work"
    as_tester "xvfb-run -a dbus-run-session -- python3 proof.py $1"
}

case "$kind" in
deb)
    apt-get install -y -qq /packages/*.deb >/dev/null
    test -s /usr/lib/Lumen/THIRD-PARTY-LICENSES.txt
    echo "installed size: $(dpkg-query -W -f='${Installed-Size}' lumen) KB without the system libraries"
    start_and_prove /usr/bin/lumen-desktop
    mkdir -p /home/tester/.local/share/app.lumen.desktop/data
    echo mine > /home/tester/.local/share/app.lumen.desktop/data/kept.txt
    apt-get remove -y -qq lumen >/dev/null
    test ! -e /usr/bin/lumen-desktop
    test ! -e /usr/bin/lumen
    test ! -e /usr/lib/Lumen
    test -s /home/tester/.local/share/app.lumen.desktop/data/kept.txt
    echo "removed: program gone, data kept"
    ;;
appimage)
    apt-get install -y -qq --no-install-recommends libegl1 libgl1 libgles2 libgbm1 libfontconfig1 libharfbuzz0b \
        libfribidi0 libx11-xcb1 libgpg-error0 fonts-dejavu-core ca-certificates >/dev/null
    if dpkg -s libwebkit2gtk-4.1-0 >/dev/null 2>&1; then
        echo "this machine already has the window library" >&2
        exit 1
    fi
    cp /packages/*.AppImage "$work/Lumen.AppImage"
    chmod +x "$work/Lumen.AppImage"
    chown -R tester "$work"
    as_tester "./Lumen.AppImage --appimage-extract >/dev/null"
    test -s "$work/squashfs-root/usr/lib/Lumen/THIRD-PARTY-LICENSES.txt"
    test -s "$work/squashfs-root/usr/lib/Lumen/APPIMAGE-LIBRARY-LICENSES.txt"
    echo "unpacked size: $(du -sm "$work/squashfs-root" | cut -f1) MB"
    start_and_prove "$work/squashfs-root/AppRun"
    as_tester "APPIMAGE_EXTRACT_AND_RUN=1 LUMEN_DATA_DIR=$work/whole xvfb-run -a dbus-run-session -- sh -c '
        ./Lumen.AppImage & pid=\$!
        for _ in \$(seq 150); do grep -q \"^server listening\" whole/desktop.log 2>/dev/null && break; sleep 1; done
        grep \"^server listening\" whole/desktop.log; found=\$?
        kill \$pid; exit \$found'"
    echo "the AppImage file itself starts"
    ;;
*)
    echo "unknown package kind: $kind" >&2
    exit 2
    ;;
esac
