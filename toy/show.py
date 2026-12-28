import subprocess as S, time, re, os
D='/private/tmp/claude-501/s/658069049275/scratchpad/krun'; os.chdir(D)
def cpu(p):
    m,s=S.run(['ps','-o','time=','-p',str(p)],capture_output=True,text=True).stdout.strip().rsplit(':',1); return int(m.split(':')[-1])*60+float(s)
k=int(open('kk.pid').read()); n0=len(open('share.log').readlines()) if os.path.exists('share.log') else 0
g=S.Popen(['./s.sh','VK_LOADER_DRIVERS_SELECT="*virtio*" ./draw 900'],stdout=S.PIPE)
for _ in range(50):
    time.sleep(.1); L=open('share.log').readlines()[n0:] if os.path.exists('share.log') else []
    ids=re.findall(r'surface (\d+)',''.join(L))
    if len(ids)==3: break
print(''.join(L)); time.sleep(.5)
v=S.Popen(['./view',','.join(ids)],stdin=g.stdout,stdout=S.PIPE,text=True); time.sleep(3)
a,b,t=cpu(k),cpu(v.pid),time.time()
S.run(['swift','win.swift',str(v.pid)]); time.sleep(6)
print('CPU: krunkit %.1f %%, viewer %.1f %%'%tuple(100*x/(time.time()-t) for x in (cpu(k)-a,cpu(v.pid)-b)))
print(v.communicate(timeout=20)[0]); print(''.join(open('share.log').readlines()[n0+3:]))
