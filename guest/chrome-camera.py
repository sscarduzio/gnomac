#!/usr/bin/python3
# Run as the desktop opens: Chrome looks for the Mac's camera (PipeWire) however it is started. Its launchers pass
# --enable-features=WebRtcPipeWireCamera, but a link opened by another app, a terminal or an installed web app may not use them, so the same
# switch goes where chrome://flags keeps it. Only while Chrome isn't running: it would write its own copy back.
import json, os, subprocess
state, flag = os.path.expanduser('~/.config/google-chrome/Local State'), 'enable-webrtc-pipewire-camera'
try:
    with open(state) as f:
        d = json.load(f)
    flags = d.setdefault('browser', {}).setdefault('enabled_labs_experiments', [])
    # chosen by hand in chrome://flags, on (@1) or off (@2): left alone
    if not any(x.split('@')[0] == flag for x in flags) and subprocess.run(['pgrep', '-xu', str(os.getuid()), 'chrome'], capture_output=True).returncode:
        flags.append(flag + '@1')
        with open(os.open(state + '.gnomac', os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600), 'w') as f:
            json.dump(d, f, separators=(',', ':'), ensure_ascii=False)
        os.replace(state + '.gnomac', state)
except (OSError, ValueError, AttributeError, TypeError) as e:
    if not isinstance(e, FileNotFoundError):  # no Chrome, or never opened
        print('chrome-camera:', type(e).__name__, flush=True)
