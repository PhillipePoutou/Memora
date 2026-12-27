let resizeSpace;
let savedSky;function cosmos(){
 let bg=document.querySelector('#cosmos');if(!bg)return;
 if(savedSky&&savedSky.width===Math.min(1700,innerWidth)&&savedSky.height===Math.min(1250,innerHeight)){bg.replaceWith(savedSky);return}savedSky=bg;const w=bg.width=Math.min(1700,innerWidth),h=bg.height=Math.min(1250,innerHeight),ctx=bg.getContext('2d')
 let seed=79,rand=()=> (seed=seed*16807%2147483647)/2147483647,field=Float32Array.from({length:65536},rand)
 function noise(x,y){
 let a=Math.floor(x),b=Math.floor(y),i=a+256*b,u=x-a,v=y-b;u*=u*(3-2*u);v*=v*(3-2*v)
 return ((1-u)*field[i&65535]+u*field[(i+1)&65535])*(1-v)+v*((1-u)*field[(i+256)&65535]+u*field[(i+257)&65535])}
 function cloud(x,y){let v=0,a=.52;for(let i=0;i<7;i++){v+=a*noise(x,y);let q=x;x=1.7*x-1.2*y;y=1.2*q+1.7*y;a*=.51}return v}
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
 const dustFrame=null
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
 period=Math.max(19600,1000*sum/(lo*382))
 for(let i=0;i<=steps;i++)clock[i]/=sum
 // Space the four positions evenly in time; never jump on the return to zero.
 }
 function angle(f){
 let l=0,r=steps
 while(r-l>1){let m=(l+r)>>1;if(clock[m]>f)r=m;else l=m}
 return (l+(f-clock[l])/(clock[r]-clock[l]))*Math.PI*2/steps
 }
 function layout(){
 w=area.clientWidth;h=area.clientHeight;vertical=w<600;area.classList.toggle('narrow',vertical);e=0
 a=vertical?h/2-41:w/2-(w<740?81:111);b=vertical?w/2-38:h/2-45
 a=Math.min(a,b*1.95)
 e=Math.min(e,Math.max(0,1-(planet.offsetWidth/2+(vertical?43:w<740?91:123))/a))
 dx=vertical?0:-e*a;dy=vertical?-e*a:0;
 planet.style.transform='translate(-50%,-50%) translate('+dx+'px,'+dy+'px)'
 timing()
 }
 function tick(t){
 if(w!==area.clientWidth||h!==area.clientHeight)layout()
 if(dustFrame)dustFrame(t,w,h)
 if(last&&motion&&!reduced&&!area.querySelector('.moon:active,.moon:focus-visible')&&!document.querySelector('dialog[open]'))phase+=Math.min(80,t-last)*2*Math.PI/period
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

