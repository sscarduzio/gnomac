# crash.py [N]: where the newest N crashes of our Mac side happened
import json,sys,glob,os
R=os.path.expanduser('~/Library/Logs/DiagnosticReports/')
for F in sorted(glob.glob(R+'virgl_render_server*.ips')+glob.glob(R+'win-*.ips'),key=os.path.getmtime)[-int((sys.argv+['1'])[1] if len(sys.argv)>1 else 1):]:
    t=open(F).read(); d=json.loads(t[t.index('\n')+1:]); im=d['usedImages']
    print('==',d['procName'],d['captureTime'],d['exception'].get('type'),d['exception'].get('subtype',''),d.get('asi',''))
    for f in d['threads'][d['faultingThread']]['frames'][:16]: print('  ',im[f['imageIndex']].get('name'), f.get('symbol'), f.get('symbolLocation'))
