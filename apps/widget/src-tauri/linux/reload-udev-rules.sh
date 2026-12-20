#!/bin/sh
# Click Widget package hook: deb postinst/postrm and rpm %post/%postun (see tauri.linux.conf.json).
# Reloads the udev rules so 70-click-widget.rules takes effect (or stops applying) and re-applies
# them to a clicker that is already plugged in. It never fails the package transaction: containers
# and chroots have no running udev.
if command -v udevadm >/dev/null 2>&1; then
  udevadm control --reload-rules || true
  udevadm trigger --subsystem-match=hidraw || true
fi
exit 0
