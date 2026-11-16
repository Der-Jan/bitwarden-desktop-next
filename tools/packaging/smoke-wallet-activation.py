#!/usr/bin/env python3
"""Exercise the actual app binary against isolated, synthetic D-Bus services."""
import argparse
import os
import select
import shlex
from pathlib import Path
import subprocess
import sys
import tempfile
import time
import uuid


def mock(kind, events):
    import dbus
    import dbus.service
    from dbus.mainloop.glib import DBusGMainLoop
    from gi.repository import GLib

    DBusGMainLoop(set_as_default=True)
    # Never use the real desktop bus, including when activation environment
    # inherits unrelated desktop variables.
    bus = dbus.bus.BusConnection(os.environ["DBUS_STARTER_ADDRESS"])
    bus.set_exit_on_disconnect(True)
    name = "org.freedesktop.secrets" if kind == "secret" else "org.kde.kwalletd5"
    names = [dbus.service.BusName(name, bus=bus, do_not_queue=True)]
    def record(value):
        with open(events, "a") as f:
            f.write(value + "\n")
    record(kind)

    class Service(dbus.service.Object):
        @dbus.service.method("org.freedesktop.Secret.Service", in_signature="sv", out_signature="vo")
        def OpenSession(self, algorithm, value):
            record("OpenSession")
            raise dbus.exceptions.DBusException("Synthetic probe: no secrets exist", name="com.example.WalletProbe")

    service = Service(bus, "/org/freedesktop/secrets")
    if kind == "wallet":
        def ready():
            names.append(dbus.service.BusName("org.freedesktop.secrets", bus=bus, do_not_queue=True))
            record("ready")
            return False
        GLib.timeout_add(250, ready)
    GLib.MainLoop().run()


def stop(process):
    if process and process.poll() is None:
        process.terminate()
        try:
            process.wait(timeout=3)
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait()


def run_case(binary, display, case):
    with tempfile.TemporaryDirectory(prefix="bw-wallet-probe-") as temp:
        root = Path(temp)
        services = root / "services"
        services.mkdir()
        runtime = root / "runtime"
        runtime.mkdir(mode=0o700)
        data = root / "data"
        profile = data / "bitwarden-desktop-next"
        secrets = profile / "secrets"
        secrets.mkdir(parents=True)
        # Startup orphan cleanup calls the production credential-store path.
        # This UUID has no associated credential and is used only on our bus.
        (secrets / f"{uuid.uuid4()}.json").write_text("{}")
        events = root / "events"
        script = Path(__file__).resolve()
        kind = "never" if case == "not-ready" else "wallet"
        def definition(name, provider):
            command = shlex.join(["/usr/bin/python3", str(script), "--mock", provider, str(events)])
            (services / (name + ".service")).write_text(
                f"[D-BUS Service]\nName={name}\nExec={command}\n")
        definition("org.kde.kwalletd5", kind)
        if case == "configured-provider":
            definition("org.freedesktop.secrets", "secret")
        config = root / "bus.conf"
        config.write_text(f'''<busconfig>
<type>session</type><listen>unix:tmpdir={root}</listen><auth>EXTERNAL</auth>
<servicedir>{services}</servicedir>
<policy context="default"><allow send_destination="*"/><allow receive_sender="*"/><allow own="*"/></policy>
</busconfig>''')
        daemon = None
        app = None
        with (root / "dbus.log").open("w") as buslog, (root / "app.log").open("w") as applog:
            try:
                daemon = subprocess.Popen(["dbus-daemon", "--nofork", "--print-address=1", f"--config-file={config}"], stdout=subprocess.PIPE, stderr=buslog, text=True)
                address = daemon.stdout.readline().strip()
                assert address.startswith("unix:"), "Private bus did not start"
                env = os.environ.copy()
                env.update(HOME=str(root / "home"), XDG_DATA_HOME=str(data),
                           XDG_CONFIG_HOME=str(root / "config"), XDG_CACHE_HOME=str(root / "cache"),
                           XDG_RUNTIME_DIR=str(runtime), DBUS_SESSION_BUS_ADDRESS=address,
                           DISPLAY=display, XDG_CURRENT_DESKTOP="GNOME" if case == "other-desktop" else "KDE",
                           KDE_FULL_SESSION="false" if case == "other-desktop" else "true",
                           KDE_SESSION_VERSION="5", LIBGL_ALWAYS_SOFTWARE="1",
                           RUST_LOG="bitwarden_desktop_next=info,warn")
                for key in ("DBUS_STARTER_ADDRESS", "DBUS_STARTER_BUS_TYPE"):
                    env.pop(key, None)
                app = subprocess.Popen([str(binary)], env=env, stdout=applog, stderr=applog)
                deadline = time.monotonic() + 18
                while time.monotonic() < deadline:
                    entries = events.read_text().splitlines() if events.exists() else []
                    log = (root / "app.log").read_text()
                    if case == "not-ready":
                        done = "not_ready" in log
                    elif case == "other-desktop":
                        done = "OS credential-store operation failed" in log
                    else:
                        done = "OpenSession" in entries
                    if done:
                        break
                    if app.poll() is not None:
                        raise AssertionError(f"App exited before probe completed: {log}")
                    time.sleep(.1)
                else:
                    raise AssertionError(f"Probe timed out: {entries}; {log}; {(root / 'dbus.log').read_text()}")
                if case == "configured-provider":
                    assert entries == ["secret", "OpenSession"], entries
                    assert "Started credential-store provider through D-Bus" not in log
                elif case == "not-ready":
                    assert entries == ["never"], entries
                elif case == "other-desktop":
                    assert not entries, entries
                else:
                    assert entries == ["wallet", "ready", "OpenSession"], entries
                    assert "Started credential-store provider through D-Bus" in log
                print(f"PASS {case}: {entries}", flush=True)
            finally:
                stop(app)
                stop(daemon)


if __name__ == "__main__":
    if len(sys.argv) > 1 and sys.argv[1] == "--mock":
        mock(sys.argv[2], sys.argv[3])
    else:
        parser = argparse.ArgumentParser()
        parser.add_argument("binary", type=Path)
        parser.add_argument("--display", help="Existing isolated X display; otherwise start Xvfb")
        parser.add_argument("--case", action="append", choices=("kwallet-activation", "configured-provider", "not-ready", "other-desktop"))
        args = parser.parse_args()
        cases = args.case or ("kwallet-activation", "configured-provider", "not-ready", "other-desktop")
        if args.display:
            for case in cases:
                run_case(args.binary.resolve(), args.display, case)
        else:
            with tempfile.TemporaryDirectory(prefix="bw-wallet-xvfb-") as temp:
                with (Path(temp) / "xvfb.log").open("w") as log:
                    xvfb = subprocess.Popen(["Xvfb", "-displayfd", "1", "-screen", "0", "1024x768x24", "-nolisten", "tcp"], stdout=subprocess.PIPE, stderr=log, text=True)
                    try:
                        assert select.select([xvfb.stdout], [], [], 10)[0], "Xvfb did not start"
                        number = xvfb.stdout.readline().strip()
                        assert number.isdigit(), "Xvfb could not allocate a display"
                        for case in cases:
                            run_case(args.binary.resolve(), ":" + number, case)
                    finally:
                        stop(xvfb)
