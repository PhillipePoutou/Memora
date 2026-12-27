const $=s=>document.querySelector(s)
const bodies=[
 ['Violette','#915aff66',['120e33','241453','402394','6444cb','9571f0','c7a6ff','f9eaff']],
 ['Bleue','#508cfc66',['080f32','11205c','203ba0','386ae9','60acff','a0e3ff','ecfcff']],
 ['Grise','#94a7dc44',['0b0f23','1d2541','364361','606e92','92a1bb','c5d3e2','f9fcff']]]
let selected=0,frame=0,last=0,phase=-.58,motion=!matchMedia('(prefers-reduced-motion: reduce)').matches
try{selected=Number(localStorage.hue)||0}catch{}
$('.brand').prepend(art(0))
// A seamless map of flowing cloud belts, sampled by longitude on a tilted sphere.
const map=new Uint8Array(2048*512),sin=Math.sin,cos=Math.cos,pi=Math.PI
const clamp=x=>Math.max(0,Math.min(x,1))
for(let j=0;j<512;j++)for(let i=0;i<2048;i++){
 const u=i*pi/1024,v=(j/512-.5)*pi
 let w=v+.085*sin(3*u+v*5)+.043*sin(6*u-4*v)+.033*sin(u*2+9*v)
 let q=w+.026*sin(10*u+14*w)+.013*sin(16*u-7*w)
 const a=sin(q*14+sin(u*3+q*6)*.6),b=sin(q*32+sin(7*u+4*w)),c=sin(59*q+.45*sin(u*9))
 const band=.43+.19*a+.105*b+.044*c+.09*sin(2*u+4*q)+.07*sin(8*q)+.09*(a>.45)+.06*(b>.68)
 map[j*2048+i]=Math.round(255*clamp(band))
}
function palette(cols){
 const out=new Uint32Array(65536),C=cols.map(h=>h.match(/../g).map(x=>parseInt(x,16)))
 for(let i=0;i<65536;i++){
 let k=clamp((i>>8)/255*1.17-.15+((i&255)/255-.5)*.39)*6,n=Math.min(5,Math.floor(k)),p=k-n
 const rgb=C[n].map((x,j)=>Math.round(x+(C[n+1][j]-x)*p))
 out[i]=0xff000000|rgb[0]|rgb[1]<<8|rgb[2]<<16
 }return out
}
const colors=bodies.map(b=>palette(b[2]))
function globe(canvas){
 const ctx=canvas.getContext('2d'),n=canvas.width,img=ctx.createImageData(n,n),pix=new Uint32Array(img.data.buffer)
 const index=new Uint32Array(n*n),uv=new Uint32Array(n*n),light=new Uint16Array(n*n)
 let count=0
 for(let y=0;y<n;y++)for(let x=0;x<n;x++){
 const X=2*(x+.5)/n-1,Y=2*(y+.5)/n-1,Z=Math.sqrt(1-X*X-Y*Y)
 if(!Z)continue
 let a=X*.9063078-Y*.4226183,b=Y*.9063078+X*.4226183
 let latitude=Math.asin(b*.983844+Z*.17903),longitude=Math.atan2(a,Z*.983844-b*.17903)
 let l=clamp(.325+.45*(-X*.64-Y*.77+Z*.26)+.21*Math.pow(1-Z,3))
 index[count]=y*n+x;uv[count]=Math.min(511,Math.floor((latitude/pi+.5)*512))*2048+(Math.floor(longitude*1024/pi)&2047)
 light[count++]=Math.floor(l*255)<<8
 }
 return (h,angle)=>{
 let lut=colors[h]
 for(let j=0;j<count;j++){
 let t=uv[j]
 pix[index[j]]=lut[light[j]+map[(t&~2047)+((t+angle)&2047)]]
 }
 ctx.putImageData(img,0,0)
 }
}
const drawGlobe=globe($('#globe'))
let spin=0,stamp=0
function rotate(t){
 if(t-stamp>=30){
 if(motion)spin=(spin+Math.min(t-stamp,80)*2048/23200)%2048
 if(motion)drawGlobe(selected,Math.floor(spin))
 stamp=t
 }
 requestAnimationFrame(rotate)
}
function choose(index){
 selected=(index+3)%3
 const [name,color]=bodies[selected]
 $('.planet').style.setProperty('--aura',color)
 $('#globe').setAttribute('aria-label','Planète '+name.toLowerCase())
 $('#list').querySelectorAll('button').forEach((b,i)=>b.setAttribute('aria-pressed',i===selected))
 drawGlobe(selected,Math.floor(spin))
 try{localStorage.hue=selected}catch{}
}
bodies.forEach(([name],i)=>{
 const btn=document.createElement('button');btn.innerHTML='<canvas width="96" height="96"></canvas><span>'+name+'</span>'
 globe(btn.firstChild)(i,0);btn.onclick=()=>choose(i);$('#list').append(btn)
})
choose(selected);requestAnimationFrame(rotate)
$('#prev').onclick=()=>choose(selected-1);$('#next').onclick=()=>choose(selected+1)
onkeydown=e=>{if($('dialog').open)return;if(e.key==='ArrowRight')choose(selected+1);if(e.key==='ArrowLeft')choose(selected-1)}
function updateMotion(){
 document.body.classList.toggle('moving',motion)
 $('#pause').setAttribute('aria-label',motion?'Mettre en pause':'Animer les J')
 $('#pause').innerHTML='<svg fill="currentColor" viewBox="0 0 24 24" width="18"><path d="'+(motion?'M5 4h5v16H5zM14 4h5v16h-5z':'M5 3L21 12L5 21Z')+'"/></svg>'
}
$('#pause').onclick=()=>{motion=!motion;updateMotion()}
const items=[
 ['Physique-chimie','J16','Gravitation universelle','#97e2dd','<ellipse rx="10" ry="4"/><ellipse rx="10" ry="4" transform="rotate(60)"/><ellipse rx="10" ry="4" transform="rotate(120)"/><circle r="1"/>'],
 ['Anglais','J2','La voix passive','#d2b9ff','<path d="M-10 6L-5-7 0 6M-8 2H-2M9-2V6"/><circle cx="5.5" cy="2" r="3.5"/>'],
 ['Français','J4','Les subordonnées','#ffb9b9','<path d="M0-6Q-5-9-10-7V7Q-5 5 0 8Q5 5 10 7V-7Q5-9 0-6V8"/>'],
 ['SVT','J8','La génétique','#bde698','<path d="M-6 6Q-12-5 9-9Q10 10-6 6ZM-9 9L3-3"/>']]
function openJ(i){
 const d=$('dialog'),info=$('#detail'),[name,j,chapter]=items[i]
 info.innerHTML='<small>'+name+' · '+j+'</small><h2>'+chapter+'</h2><p>Que retiens-tu de ce chapitre avant de réviser ?</p><input aria-label="Souvenirs du cours" type="range"><output>50 %</output><button class="done">Commencer</button>'
 $('input').oninput=e=>$('output').textContent=e.target.value+' %'
 $('.done').onclick=()=>{info.innerHTML='<small>'+name+' · '+j+'</small><h2>'+chapter+'</h2><p>Reprends ton cours et vérifie les notions dont tu te souvenais.</p><button class="done">J terminé</button>'
 $('.done').onclick=()=>{items.splice(i,1);d.close();render()}}
 d.showModal()
}
$('.planet').onclick=()=>{if(items.length)openJ(0);else location.reload()}
function render(){
 cancelAnimationFrame(frame);last=0
 document.querySelectorAll('.moon').forEach(n=>n.remove())
 items.forEach(([name,j,chapter,tone,path],i)=>{
 let b=document.createElement('button');b.className='moon';b.dataset.slot=i*4/items.length;b.title=chapter
 b.style.setProperty('--tone',tone);b.innerHTML='<i><svg viewBox="-12 -12 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round">'+path+'</svg></i><span><b>'+name+'</b><small>'+j+'</small></span>'
 b.onclick=()=>openJ(i);$('#space').append(b)
 })
 $('.title p').textContent=items.length?items.length+' J à réviser':'Tous les J sont faits !'
 if(!items.length){$('.launch').textContent='Recommencer';$('.planet').setAttribute('aria-label','Recommencer')}
 orbitScene($('#space'),false)
}
updateMotion();cosmos();render()
