set -eu
export GSETTINGS_BACKEND=memory
exec 3>&1
trap 'tail -n 40 /tmp/gnome.log /tmp/portal*.log /tmp/pipewire.log || true' EXIT
pipewire >/tmp/pipewire.log 2>&1 &
wireplumber >/tmp/wp.log 2>&1 &
gnome-shell --nested --wayland --wayland-display=wayland-test --no-x11 >/tmp/gnome.log 2>&1 &
export WAYLAND_DISPLAY=wayland-test
sleep 7
test -S "$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY"
xdotool key Escape
sleep 1
xdotool search --onlyvisible --name . getwindowname %@ || true
export GDK_BACKEND=wayland
dbus-update-activation-environment WAYLAND_DISPLAY DISPLAY XDG_CURRENT_DESKTOP XDG_SESSION_TYPE GDK_BACKEND XDG_RUNTIME_DIR
/usr/libexec/xdg-desktop-portal-gnome >/tmp/portal-gnome.log 2>&1 &
sleep 2
/usr/libexec/xdg-desktop-portal -v >/tmp/portal.log 2>&1 &
sleep 3
/usr/bin/python3 -u Scripts/wayland_session.py
