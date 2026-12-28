(async()=>{const o=[],s=t=>new Promise(r=>setTimeout(r,t)),pc=(a,p)=>a.length?+a.sort((x,y)=>x-y)[Math.min(a.length-1,a.length*p|0)].toFixed(1):0; for(let i=0;i<16;i++){ v.pause(); await s(300+Math.random()*50); await v.play(); await s(700);
let q=v.getVideoPlaybackQuality(),d=q.droppedVideoFrames,t=performance.now(),ts=[],late=[],ph=[],go=true;
const r=x=>{ts.push(x);late.push(performance.now()-x);if(go)requestAnimationFrame(r)};requestAnimationFrame(r);
const cb=(n,x)=>{ph.push(x.presentationTime-x.mediaTime*1000);if(go)v.requestVideoFrameCallback(cb)};v.requestVideoFrameCallback(cb);
await s(2500);go=false;q=v.getVideoPlaybackQuality();const D=ts.slice(1).map((x,j)=>x-ts[j]),P=ph.map(x=>x-ph[0]);
o.push({drop:q.droppedVideoFrames-d,tick:[pc([...D],.01),pc([...D],.1),pc([...D],.9),pc([...D],.99)],over20:D.filter(x=>x>20).length,late:[pc([...late],.5),pc([...late],.95)],ph:[pc([...P],.02),pc([...P],.98)],shown:ph.length})}
return o.map(x=>JSON.stringify(x)).join('\n')})()
