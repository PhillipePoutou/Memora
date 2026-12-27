let resizeSpace;
let savedSky;function cosmos(){
 let bg=document.querySelector('#cosmos');if(!bg)return;
 if(savedSky&&savedSky.width===Math.min(1700,innerWidth)&&savedSky.height===Math.min(1250,innerHeight)){bg.replaceWith(savedSky);return}savedSky=bg;const w=bg.width=Math.min(1700,innerWidth),h=bg.height=Math.min(1250,innerHeight),ctx=bg.getContext('2d')
 let seed=79,rand=()=> (seed=seed*16807%2147483647)/2147483647,field=Float32Array.from({length:65536},rand)
 function noise(x,y){
 let a=Math.floor(x),b=Math.floor(y),i=a+256*b,u=x-a,v=y-b;u*=u*(3-2*u);v*=v*(3-2*v)
 return ((1-u)*field[i&65535]+u*field[(i+1)&65535])*(1-v)+v*((1-u)*field[(i+256)&65535]+u*field[(i+257)&65535])}
 function cloud(x,y){let v=0,a=.52;for(let i=0;i<7;i++){v+=a*noise(x,y);let q=x;x=1.7*x-1.2*y;y=1.2*q+1.7*y;a*=.51}return v}
 if(!vapour){
 vapour=document.createElement('canvas');vapour.width=vapour.height=480
 const vc=vapour.getContext('2d'),im=vc.createImageData(480,480)
 for(let j=0,k=0;j<480;j++)for(let i=0;i<480;i++,k+=4){
 const x=i/240-1,y=j/240-1,r=Math.hypot(x,y),warp=cloud(3*x+9,3*y+9)
 const f=cloud(x*4+10+warp*3,y*6+5+warp*3)
 const amp=Math.max(0,1-r*r)**2*Math.max(0,f-.24)**2*4
 im.data[k]=75+95*warp;im.data[k+1]=111;im.data[k+2]=255;im.data[k+3]=255*amp}
 vc.putImageData(im,0,0)}
 let img=ctx.createImageData(w,h),p=img.data;
 for(let j=0,k=0;j<h;j++)for(let i=0;i<w;i++,k+=4){
 const x=i/w,y=j/h,X=5*i/h,Y=5*y,t=noise(X*.55,Y*.55),v=cloud(X+t*3,Y+8+t),d=y+x*.68-.94+.36*(v-.5)+.19*Math.sin(7*x),b=Math.exp(-d*d*19),dust=cloud(X*2+v*3,Y*2+9),l=b*(.13+Math.pow(v,3)*2.6)*(.25+dust*1.6),a=rand()*3;
 p[k]=5+a+l*(45+95*t);p[k+1]=8+a+l*(28+52*(1-t));p[k+2]=25+a+18*v+l*(120+57*(1-t));p[k+3]=255}
 ctx.putImageData(img,0,0);ctx.globalCompositeOperation='lighter'
 for(let i=0;i<w*h/240;i++){
 let x=rand()*w,y=rand()*h,r=rand()**8,col=rand()>.7?'#ffd4c2':'#bfdcff'
 ctx.globalAlpha=.22+rand()*.63;ctx.fillStyle=col;ctx.fillRect(x,y,.5+r*1.2,.5+r*1.2)
 if(r>.88){let g=ctx.createRadialGradient(x,y,0,x,y,10);g.addColorStop(0,'#defaff');g.addColorStop(.21,'#789bff66');g.addColorStop(1,'#667aff00');ctx.fillStyle=g;ctx.fillRect(x-10,y-10,20,20);if(r>.978){ctx.fillStyle='#efffff88';ctx.fillRect(x-5,y,11,1);ctx.fillRect(x,y-6,1,13)}}}
}
window.addEventListener('resize',()=>{clearTimeout(resizeSpace);resizeSpace=setTimeout(cosmos,200)})
function orbitScene(area,reduced){
 const moons=[...area.querySelectorAll('.moon')],planet=area.querySelector('.planet')
 const spinWorld=mountWorld(planet)
 const dustFrame=!reduced&&animateDust(area)
 let w,h,vertical,a,b,e,dx,dy
 // Cache one revolution. For screen speed v = K / distance²,
 // each short screen arc ds takes dt = ds * distance² / K.
 let clock=[],period,steps=2048
 function timing(){
 clock=[0];let sum=0,lo=Infinity
 for(let j=1;j<=steps;j++){
 const t=(j-.5)*Math.PI*2/steps,cs=Math.cos(t),sn=Math.sin(t)
 const ds=Math.hypot(a*sn,b*cs)*Math.PI*2/steps,r2=(a*(cs-e))**2+(b*sn)**2
 sum+=ds*r2;clock.push(sum);lo=Math.min(lo,r2)
 }
 period=Math.max(16800,1000*sum/(lo*382))
 for(let i=0;i<=steps;i++)clock[i]/=sum
 // Space the four positions evenly in time; never jump on the return to zero.
 }
 function angle(f){
 let l=0,r=steps
 while(r-l>1){let m=(l+r)>>1;if(clock[m]>f)r=m;else l=m}
 return (l+(f-clock[l])/(clock[r]-clock[l]))*Math.PI*2/steps
 }
 function layout(){
 w=area.clientWidth;h=area.clientHeight;vertical=w<600;area.classList.toggle('narrow',vertical);e=vertical?.28:w<740?.25:.41
 a=vertical?h/2-41:w/2-(w<740?81:111);b=vertical?w/2-38:h/2-45
 a=Math.min(a,b*1.66)
 e=Math.min(e,Math.max(0,1-(planet.offsetWidth/2+(vertical?43:w<740?91:123))/a))
 dx=vertical?0:-e*a;dy=vertical?-e*a:0;
 planet.style.transform='translate(-50%,-50%) translate('+dx+'px,'+dy+'px)'
 timing()
 }
 function tick(t){
 if(w!==area.clientWidth||h!==area.clientHeight)layout()
 if(!reduced)spinWorld(t)
 if(dustFrame)dustFrame(t,w,h)
 if(last&&!reduced&&!area.querySelector('.moon:active,.moon:focus-visible')&&!document.querySelector('.modalback'))phase+=Math.min(80,t-last)*2*Math.PI/period
 last=t
 moons.forEach((m,i)=>{
 const f=phase/(2*Math.PI)+Number(m.dataset.slot)/4
 const E=angle(f-Math.floor(f))
 let x=-a*Math.cos(E),y=-b*Math.sin(E)
 m.style.transform='translate(-50%,-50%) translate('+(vertical?y:x)+'px,'+(vertical?x:y)+'px)';m.style.setProperty('--pos',m.style.transform)
 })
 if(!reduced)frame=requestAnimationFrame(tick)}
 tick(0);if(reduced){resizeSpaceObserver=new ResizeObserver(()=>tick(0));resizeSpaceObserver.observe(area)}
}
let resizeSpaceObserver;

let motion= !matchMedia('(prefers-reduced-motion: reduce)').matches
try{const m=localStorage.getItem('memora-motion');if(m!==null)motion=m==='on'}catch{}
function motionControl(){
 document.body.classList.toggle('moving',motion)
 const tools=document.querySelector('.today .actionsTop')
 if(!tools)return
 let button=document.getElementById('motion')
 if(!button){
 button=document.createElement('button');button.id='motion';tools.insertBefore(button,tools.lastChild)
 button.onclick=()=>{
 motion=!motion
 try{localStorage.setItem('memora-motion',motion?'on':'off')}catch{}
 animateScene()
 }
 }
 button.title=motion?'Mettre les animations en pause':'Animer le ciel et les J'
 button.setAttribute('aria-label',button.title)
 button.innerHTML='<svg width="20" height="20" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">'+(motion?'<rect x="5" y="4" width="5" height="16" rx="1.5"/><rect x="14" y="4" width="5" height="16" rx="1.5"/>':'<path d="M5 3L21 12L5 21Z"/>')+'</svg>'
}
let skyTime=0
function animateDust(area){
 const layer=document.createElement('canvas')
 layer.className='current';layer.setAttribute('aria-hidden','true');area.prepend(layer)
 const ctx=layer.getContext('2d')
 let seed=714,rand=()=> (seed=seed*16807%2147483647)/2147483647
 const dust=Array.from({length:360},()=>[rand(),rand(),rand(),rand()])
 let prev=0
 return function(t,w,h){
 if(layer.width!==w||layer.height!==h){layer.width=w;layer.height=h}
 if(prev)skyTime+=Math.max(0,Math.min(90,t-prev))*.001
 prev=t
 ctx.clearRect(0,0,w,h)
 ctx.globalCompositeOperation='lighter'
 ctx.save()
 ctx.translate(.61*w,.47*h)
 ctx.rotate(-.43+.12*Math.sin(skyTime*.35))
 ctx.scale(.68*w,.36*h)
 ctx.rotate(skyTime*.09)
 ctx.globalAlpha=.52+.09*Math.sin(skyTime*.61)
 ctx.drawImage(vapour,-1,-1,2,2)
 ctx.restore()
 for(const [a,b,z,u] of dust){
 const r=.03+.77*a,angle=b*6.283+skyTime*(.032+z*.098)/(r+.42)
 const x=w*(.58+r*Math.cos(angle)),y=h*(.49+r*Math.sin(angle)-.3*r*Math.cos(angle))
 if(x<0||y<0||x>w||y>h)continue
 ctx.globalAlpha=(.4+.22*Math.sin(skyTime*2+u*50))*(.5+z*.5)
 ctx.fillStyle=u>.6?'#a4d6ff':'#e9d8ff'
 let size=.7+z*1.35;ctx.fillRect(x,y,size,size)
 if(u>.92){ctx.globalAlpha*=.25;ctx.fillRect(x-2,y,6,1);ctx.fillRect(x,y-2,1,6)}
 }
 const p=((skyTime+.18)%9)/1.9
 if(p<1){
 let x=w*(.91-.58*p),y=h*(.23+.46*p),dx=w*.13,dy=-h*.103
 ctx.globalAlpha=.88*Math.sin(Math.PI*p)
 let g=ctx.createLinearGradient(x,y,x+dx,y+dy)
 g.addColorStop(0,'#ffffff');g.addColorStop(.24,'#afdfff88');g.addColorStop(1,'#968fff00')
 ctx.strokeStyle=g;ctx.lineWidth=1.6;ctx.beginPath();ctx.moveTo(x,y);ctx.lineTo(x+dx,y+dy);ctx.stroke()
 ctx.fillStyle='#ffffff';ctx.beginPath();ctx.arc(x,y,2,0,Math.PI*2);ctx.fill()
 }
 }
}
let vapour
