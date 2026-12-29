#!/usr/bin/python3
# The machine's part of e2e-agents.sh: in its open desktop a terminal that runs every coding
# agent, their desktop apps started from their launchers, and T3 Code, which must find the agents. With names of apps: only those.
import json, os, subprocess, sys, time
HERE, HOME, UID = os.path.dirname(os.path.abspath(__file__)), os.path.expanduser('~'), os.getuid()
KDE = os.path.exists('/usr/bin/kwin_wayland')
sh = lambda c, **k: subprocess.run(c, shell=True, capture_output=True, text=True, **k).stdout.strip()
AGENTS = 'claude codex opencode omp agy'.split()
APPS = {'ChatGPT': ('chatgpt.desktop', 'chatgpt'), 'OpenCode': ('gnomac-opencode.desktop', 'ai.opencode.desktop'),
        'Antigravity': ('gnomac-antigravity.desktop', 'antigravity')}


def desk():
    """The desktop's own environment."""
    shell = sh(f'pgrep -xu {UID} {"plasmashell" if KDE else "gnome-shell"}').split()[0]
    return dict(v.split('=', 1) for v in open(f'/proc/{shell}/environ').read().split('\0') if '=' in v)


def check(what, good, saw=''):
    print(('PASS ' if good else 'FAIL ') + what + ('' if good else f': {saw}'), flush=True)


def browser():
    return [sh(f'xdg-mime query default x-scheme-handler/{s}', env=desk()) for s in ('http', 'https')]


def windows(names):
    for name in names:
        entry, app = APPS[name]
        r = subprocess.run(['python3', f'{HERE}/e2e-guest.py', 'launch', entry, app], capture_output=True, text=True)
        check(f'{name} starts from its launcher, shows its window and stays', r.returncode == 0, (r.stdout + r.stderr)[-400:])
        sh(f'pkill -u {UID} -f "^(/usr/lib/chatgpt|{HOME}/Applications/(opencode|antigravity)|/tmp/.mount_|{HOME}/.local/share/rune-opencode)"')
        time.sleep(3)


if sys.argv[1:]:
    windows(sys.argv[1:])
    sys.exit()
out = '/tmp/e2e-agents.txt'
if os.path.exists(out):
    os.remove(out)
run = '; '.join(f'echo "{a}: $({a} --version </dev/null 2>&1 | head -1)"' for a in AGENTS)
term = ['konsole', '-e'] if KDE else ['ptyxis', '--standalone', '--']
subprocess.Popen([*term, 'bash', '-ic', f'{{ {run}; }} > {out}.new; mv {out}.new {out}'], env=desk(), stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
for _ in range(60):
    time.sleep(1)
    if os.path.exists(out):
        break
said = dict(x.split(': ', 1) for x in open(out).read().splitlines() if ': ' in x) if os.path.exists(out) else {}
for a in AGENTS:
    check(f'{a} runs in the desktop\'s terminal ({said.get(a, "")})', any(c.isdigit() for c in said.get(a, '')) and 'not found' not in said[a], said)
before = browser()
windows(APPS)
sh('rm -rf ~/.t3/caches')
r = subprocess.run(['python3', f'{HERE}/e2e-guest.py', 'launch', 't3code-appimage.desktop', 't3code'], capture_output=True, text=True)
for name, a in ('claudeAgent', 'claude'), ('codex', 'codex'):
    p = os.path.expanduser(f'~/.t3/caches/{name}.json')
    for _ in range(30):
        if os.path.exists(p):
            break
        time.sleep(1)
    d = json.load(open(p)) if os.path.exists(p) else {}
    check(f'T3 Code finds {a} {d.get("version")}', d.get('installed') and d.get('version') and d['version'] in said.get(a, ''), [r.stdout[-200:], d.get('message')])
sh(f'pkill -xu {UID} t3code')
check('links still open where they did', browser() == before, [before, browser()])
