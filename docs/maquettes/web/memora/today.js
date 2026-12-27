const dayDemo=(()=>{
const tau=2*Math.PI,{cos,sin,abs,pow}=Math
let passed=2,t=0,last=0,freeze=false,ctx,W,H,X,Y,w,h,dpr,nodes=[],points=[],sparks=[],pulse=-10,frame=0,net,center=[],stamp=0,reduce=matchMedia('(prefers-reduced-motion: reduce)').matches
const initial=()=>[
 [0,7,'Calcul littéral',1,'Passer d’une expression développée à une forme factorisée et vérifier que les deux écritures sont équivalentes.',['Réduire une expression','Développer avec la double distributivité','Factoriser par un facteur commun','Vérifier en remplaçant la lettre par un nombre']],
 [2,3,'La voix passive',0,'Transformer des phrases du texte sur Global Citizen en conservant le temps du verbe.',['Repérer le complément d’objet direct','Conjuguer be au bon temps','Retrouver le participe passé','Transformer deux phrases sans aide']],
 [4,15,'Le système nerveux',0,'Retracer le trajet du message nerveux entre la perception d’un signal et le mouvement.',['Identifier le récepteur sensoriel','Distinguer les nerfs sensitifs et moteurs','Dessiner le trajet du message nerveux']],
 [3,1,'Gravitation universelle',1,'Étudier l’attraction entre la Terre et un satellite et représenter les forces exercées sur chacun.',['Retrouver la formule de la gravitation','Convertir les masses et les distances','Calculer la valeur de la force','Tracer les deux vecteurs forces']]
]
let tasks=initial()
const esc=s=>s.replaceAll('&','&amp;').replaceAll('<','&lt;').replaceAll('>','&gt;')
function today(){
 settle(false);page=0;styleNav(mode);$('hint').textContent=''
 $('view').innerHTML='<div id="jour" data-look="1"><div id="sky"></div><canvas id="fx"></canvas><div class="tHead"><div><h1>Aujourd’hui</h1><div class="date">'+new Date().toLocaleDateString('fr-FR',{weekday:'long',day:'numeric',month:'long',year:'numeric'})+'</div></div><div class="tActions"><button class="pill" aria-label="Nouveau J" onclick="dayDemo.add()">'+icon('plus')+'<span>Nouveau J</span></button><button id="still" class="pill round" onclick="dayDemo.stop()"></button></div></div><div id="arena"><div id="turnBrain" aria-label="Tourner le cerveau avec la souris ou les flèches" tabindex="0"></div><div id="sat"></div><button class="launch" onclick="dayDemo.review(0)"></button></div><div class="tFoot"><div class="brief" id="progress"></div></div></div>'
 mountDailyNotes();bindBrain();window.scrollTo(0,0);ctx=$('fx').getContext('2d');last=0;cancelAnimationFrame(frame);initBrain();tick(performance.now())
}
function stop(){reduce=!reduce;updatePause()}
function updatePause(){$('still').innerHTML=icon(reduce?'play':'pause');$('still').ariaLabel=reduce?'Animer':'Pause';$('jour').classList.toggle('still',reduce);lucide.createIcons()}
function initBrain(){
 freeze=false;pulse=-10;if(!net)net=network()
 render();updatePause();resize()
}
let slots=[],prior=[],entered=[]
function render(){
 held=null;arrange=true
 const visible=tasks.slice(0,4)
 const occupied=prior.flatMap((task,i)=>visible.includes(task)?[slots[i]]:[])
 const free=[0,1,2,3].filter(id=>!occupied.includes(id))
 const next=visible.map(task=>prior.includes(task)?slots[prior.indexOf(task)]:free.shift())
 entered=visible.map(task=>prior.includes(task)?-1:t)
 slots=next;prior=visible
 $('arena').querySelector('.launch').style.opacity=''

 let n=tasks.length,total=passed+n,p=Math.round(100*passed/total),ar=$('arena')
 $('turnBrain').hidden=!n;let b=ar.querySelector('.launch');b.style.display=n?'flex':'none';b.innerHTML=icon('play')+'Commencer'
 $('progress').innerHTML='<div class="gauge" style="--p:'+p+'%"><span>'+p+'%</span></div><div><b>'+passed+' / '+total+' J terminés</b><small>Progression du jour</small></div>'
 $('sat').innerHTML=n?tasks.slice(0,4).map(([m,j,title,late],i)=>'<button class="chip" style="--color:'+prefs(m).color+'" onclick="dayDemo.review('+i+')" aria-describedby="hintJ'+i+'"><span class="dotJ">'+drawing(m)+'</span><span><b>'+courses[m][0]+'</b><small>J'+j+(late?' · <i>En retard</i>':' · Aujourd’hui')+'</small></span><span class="tip" id="hintJ'+i+'">'+esc(title)+'</span></button>').join(''):'<div class="finishText">Tous tes J sont faits !<button class="pill" onclick="dayDemo.reset()">Rejouer la démo</button></div>'
 if(!n){
  const msg=$('sat').querySelector('.finishText')
  msg.style.opacity=0;msg.inert=true;msg.innerHTML='Tous tes J sont faits !<div><button class="pill" onclick="dayDemo.replay()">↻ Revoir l’immersion</button><button class="pill" onclick="dayDemo.reset()">'+(demoBack?'Retour aux J':'Rejouer la démo')+'</button></div>'
 }
 nodes=[...ar.querySelectorAll('.chip')];nodes.forEach((el,i)=>{bindCard(el,tasks[i]);el.onpointerenter=()=>freeze=true;el.onpointerleave=()=>freeze=false;el.onfocus=()=>freeze=true;el.onblur=()=>freeze=false})
 freeze=false;lucide.createIcons()
}
function reset(){if(demoBack){leavePreview();return}tasks=initial();passed=2;initBrain()}
function form(title,content,submit,handler){
 let dlg=$('detail');if(!dlg.open){const clean=dlg.cloneNode(false);dlg.replaceWith(clean);dlg=clean}dlg.innerHTML='<form class="jform"><div class="line"><h2>'+esc(title)+'</h2><button type="button" class="choice" aria-label="Fermer" onclick="this.closest(\'dialog\').close()">×</button></div>'+content+'<button class="primary">'+submit+'</button></form>';subjectPicker(dlg.querySelector('#matiere'));dlg.querySelector('form').onsubmit=e=>{e.preventDefault();handler()};if(!dlg.open)dlg.showModal()
}
function add(){
 leavePreview()
 settle()
 form('Nouveau J','<label>Matière<select id="matiere">'+options(0)+'</select></label><label>Chapitre<input id="chapter" required maxlength="54" placeholder="Ex. Calcul littéral"></label><label>Description<textarea id="summaryJ" rows="2" maxlength="400" placeholder="Qu’avez-vous vu en cours ?"></textarea></label><label>Notions à réviser<textarea id="itemsJ" rows="3" maxlength="800" placeholder="Une notion par ligne"></textarea></label>','Ajouter à la démo',()=>{
  let title=$('chapter').value.trim()
  if(!title)return
  const items=$('itemsJ').value.split(/\n/).map(x=>x.trim()).filter(Boolean)
  tasks.unshift([+$('matiere').value,0,title,0,$('summaryJ').value.trim(),items])
  $('detail').close();render()
 })
}
const sessions=new WeakMap()
function review(i){
 if(flight)return
 const task=tasks[i],[m,j,title,late,summary,items]=task
 const state=sessions.get(task)||{score:60,done:new Set(),started:false}
 sessions.set(task,state)
 const info='<div class="jInfo" style="--subject:'+prefs(m).color+'"><span class="jIcon">'+drawing(m)+'</span><strong>'+esc(courses[m][0])+'</strong><span class="jBadge">J'+j+'</span><span class="jDue'+(late?' late':'')+'">'+(late?'En retard':'Aujourd’hui')+'</span></div>'
 const desc=summary?'<div class="jDesc"><b>Description</b><div>'+esc(summary)+'</div></div>':''
 function decorate(){
  const dlg=$('detail'),h=dlg.querySelector('h2')
  h.parentElement.insertAdjacentHTML('afterbegin',info)
  h.parentElement.after(h)
  dlg.scrollTop=0
 }
 function study(){
  state.started=true
  const checklist=items.length?'<div class="jList"><div class="line"><strong>Notions à réviser</strong><span id="jCount"></span></div>'+items.map((v,k)=>'<label><input type="checkbox" '+(state.done.has(k)?'checked':'')+'><span>'+esc(v)+'</span></label>').join('')+'</div>':'<p>Explique ce chapitre avec tes propres mots, puis vérifie les points oubliés dans ton cours.</p>'
  form(title,desc+'<div class="jScore">Souvenir avant révision <strong>'+state.score+' %</strong></div>'+checklist,'Terminer ce J',()=>{
   $('detail').close();complete(i)
  })
  decorate()
  const count=()=>{if(items.length)$('jCount').textContent=state.done.size+' / '+items.length}
  $('detail').querySelectorAll('.jList input').forEach((el,k)=>el.onchange=()=>{if(el.checked)state.done.add(k);else state.done.delete(k);count()})
  count()
 }
 if(state.started)return study()
 form(title,desc+'<p>Quel pourcentage du cours as-tu retenu ?</p><div id="recall"><div class="mScale"><output id="result" for="memory"></output><input id="memory" aria-label="Mémorisation" type="range" min="0" max="100" step="1" value="'+state.score+'"></div><div class="mEnds"><span>Rien</span><span>Tout</span></div></div>','Commencer la révision',study)
 decorate()
 recallPicker()
 $('memory').addEventListener('input',e=>state.score=+e.target.value)
}
function resize(){
 arrange=true
 let r=$('fx').getBoundingClientRect(),a=$('arena').getBoundingClientRect();w=a.width;h=a.height;X=a.left-r.left;Y=a.top-r.top;W=r.width;H=r.height;dpr=Math.min(1.7,devicePixelRatio);ctx.canvas.width=W*dpr;ctx.canvas.height=H*dpr;ctx.setTransform(dpr,0,0,dpr,X*dpr,Y*dpr)
}
const glows=new Map();function light(c,x,y,r,col,a=1){let cv=glows.get(col);if(!cv){cv=document.createElement("canvas");cv.width=cv.height=64;let gctx=cv.getContext("2d"),g=gctx.createRadialGradient(32,32,0,32,32,32);g.addColorStop(0,col);g.addColorStop(.24,col+"75");g.addColorStop(1,col+"00");gctx.fillStyle=g;gctx.fillRect(0,0,64,64);glows.set(col,cv)}c.globalAlpha=a;c.drawImage(cv,x-r,y-r,2*r,2*r);c.globalAlpha=1}
function line(c,a,b,col,l){c.strokeStyle=col;c.lineWidth=l;c.beginPath();c.moveTo(...a);c.lineTo(...b);c.stroke()}
let seed=62;const rnd=()=>((seed=seed*16807%2147483647)/2147483647)
const stars=Array.from({length:550},()=>[rnd(),rnd(),rnd(),rnd()*tau])
let phase=0,yaw=0,tilt=0,drag=null,spinAt=0,vx=0,vy=0
function halt(){vx=vy=0}
function turn(dx,dy){
 yaw+=dx;tilt=Math.max(-1.57,Math.min(1.57,tilt+dy));spinAt=t+3
}
function glide(dt){
 if(reduce||flight||$('detail').open){halt();return}
 if(drag||(!vx&&!vy))return
 const decay=Math.exp(-dt/.22),step=.22*(1-decay)
 turn(vx*step,vy*step)
 vx*=decay;vy*=decay
 if(Math.hypot(vx,vy)<.018)halt()
}
function bindBrain(){
 const pad=$('turnBrain')
 drag=null;halt()
 pad.onpointerdown=e=>{
  if(e.button!==0||drag||flight)return
  halt();drag={x:e.clientX,y:e.clientY,id:e.pointerId,time:e.timeStamp}
  pad.setPointerCapture(e.pointerId)
 }
 pad.onpointermove=e=>{
  if(!drag||drag.id!==e.pointerId)return
  const dx=(e.clientX-drag.x)*.0063,dy=(e.clientY-drag.y)*.0054
  const dt=Math.max(.004,(e.timeStamp-drag.time)/1000),k=1-Math.exp(-dt/.045)
  turn(dx,dy)
  vx+=(dx/dt-vx)*k;vy+=(dy/dt-vy)*k
  Object.assign(drag,{x:e.clientX,y:e.clientY,time:e.timeStamp})
 }
 pad.onpointerup=e=>{
  if(!drag||drag.id!==e.pointerId)return
  const gain=reduce?0:Math.exp(-Math.max(0,e.timeStamp-drag.time-16)/42)*Math.min(1,2.4/(Math.hypot(vx,vy)||1))
  vx*=gain;vy*=gain;drag=null
 }
 pad.onpointercancel=pad.onlostpointercapture=e=>{if(drag?.id===e.pointerId){drag=null;halt()}}
 pad.onkeydown=e=>{
 let dir={ArrowUp:[0,-.12],ArrowDown:[0,.12],ArrowLeft:[-.16,0],ArrowRight:[.16,0]}[e.key]
 if(dir){e.preventDefault();halt();turn(...dir)}
 if(e.key==='Home')resetAngle()
 }
 function resetAngle(){halt();phase=0;yaw=0;tilt=0;spinAt=t+3}
}
function network(){
 // 3D surface samples. Displace the cortical surface along its normals.
 const cloud=[],links=[],hot=[],targets=[],bins=new Map()
 const soften=x=>Math.sign(x)*abs(x)**.85
 function push(x,y,z,side,f,bright){
   let p={x,y,z,side,f,bright,u:0,v:0,depth:0,glint:bright?abs(sin(x*13.7+y*31.61+z*7.31))**12:0}
   cloud.push(p)
   if(bright){
    let bx=Math.floor(x/36),by=Math.floor(y/36),bz=Math.floor(z/36),near=[]
    for(let i=bx-1;i<=bx+1;i++)for(let j=by-1;j<=by+1;j++)for(let k=bz-1;k<=bz+1;k++){
      for(let q of bins.get(i+':'+j+':'+k)||[]){
       let d=(q.x-x)**2+(q.y-y)**2+(q.z-z)**2
       if(q.side===side&&d<1550&&d>36)near.push([q,d])
      }
    }
    near.sort((a,b)=>a[1]-b[1]).slice(0,4).forEach(([q])=>links.push([p,q]))
    let key=bx+':'+by+':'+bz
    if(!bins.has(key))bins.set(key,[])
    bins.get(key).push(p);hot.push(p)
   }
 }
 // Sculpt paired folds in frontal coordinates, fading into the lateral folds.
 const folds=[
 [[-4,-126],[29,-139],[55,-147],[73,-146]],
 [[-3,-85],[40,-93],[51,-106],[85,-108],[112,-132]],
 [[-5,-49],[37,-55],[65,-48],[89,-64],[90,-91]],
 [[-4,-11],[51,-19],[87,-9],[111,-12],[118,-29]],
 [[-3,24],[41,14],[92,28],[114,19]],
 [[23,92],[33,59],[52,43],[85,54],[114,88]],
 [[113,-103],[131,-72],[121,-58],[143,-35],[148,10],[134,28]],
 [[160,-69],[154,-46],[173,-20],[163,9],[165,40]],
 [[155,63],[141,46],[121,46],[111,37]],
 [[59,105],[71,79],[88,90]]
 ]
 let map=new Float32Array(240*400).fill(900)
 for(let path of folds)for(let i=0;i<path.length-1;i++){
  const [a,b,c,d]=[path[i-1]||path[i],path[i],path[i+1],path[i+2]||path[i+1]]
  for(let n=0;n<=25;n++){
   let l=n/25
   let [u,v]=b.map((q,j)=>q+.5*l*(c[j]-a[j]+l*(2*a[j]-5*q+4*c[j]-d[j]+l*(3*(q-c[j])+d[j]-a[j]))))
   for(let j=Math.max(0,Math.floor(u)-25);j<=u+25;j++)for(let k=Math.floor(v)-25;k<=v+25;k++){
    let ix=(k+200)*240+j;map[ix]=Math.min(map[ix],(j-u)**2+(k-v)**2)
   }
  }
 }
 const sp=(v,e)=>Math.sign(v)*abs(v)**e
 for(let side of [-1,1]){
  for(let i=0;i<11400;i++){
   // Split one continuous outer surface at x=0, without separate frontal caps.
   const v=1-2*(i+.5)/11400,u=(i*1.199981615)%Math.PI-Math.PI/2
   const r=Math.sqrt(1-v*v),a=r*cos(u),d=r*sin(u)
   const bell=(u,width)=>Math.exp(-((u/width)**2))
   const q=sp(d,.87),lower=Math.max(0,v)
   let x=2+184*a*(1+.18*(1-a))*(1+.09*v-.14*q*q-.04*q)
   const cleft=bell(x,13)
   let z=218*q-8*q*cleft
   const temporal=bell(q-.33,.24),occipital=bell(q+.78,.28)
   let y=-48-15*q+143*sp(v,.92)+12*cleft*(-v)
   y+=lower*(28*temporal+56*occipital-28*bell(q+.23,.29)-23*bell(q-.72,.25))
   y+=24*q*q
   // Lateral fissure above the temporal lobe.
   const lateral=bell(y-9-.24*z-12*sin(z*.019),10)*bell(z-20,110)*Math.max(0,a)
   x-=20*lateral
   let f=sin(.087*x+1.7*sin(.052*z+.03*y))+cos(.083*y+.9*sin(.047*x)+1.4*cos(.052*z))+sin(.071*z+.075*x+1.5*cos(.06*y))
   let mix=Math.max(0,Math.min(1,(d-.05)*2.1))
   let dist=map[Math.round(y+200)*240+Math.round(x)]??900
   let sulcus=Math.max(lateral,mix*Math.exp(-dist/80)+(1-mix)*Math.exp(-f*f*2.5))
   let ridge=5*cos(.039*z+.054*y)+3*cos(.041*x+.07*z)-16*sulcus
   // Keep the fold shading, but fade displacement near the silhouette.
   ridge*=.87-.61*d*d
   x+=ridge*a;y+=ridge*v;z+=ridge*d
   push(side*x,y,z,side,(1-.76*sulcus)*Math.min(1,.5+x/18),rnd()<.044)
  }
  for(let i=0;i<1350;i++){
   let u=i*2.39996323,b=2*(i+.5)/1350-1,r=Math.sqrt(1-b*b)
   push(side*(57+57*r*cos(u)),101+49*b,-83+87*r*sin(u)+8*b,side,.8+.23*sin(b*48+cos(u)*2),rnd()<.044)
  }
 }
 for(let i=0;i<1250;i++){
   let a=i*2.39996323,b=i/1250,r=27-16*b+9*Math.exp(-((b-.3)**2)/.031)
   push(cos(a)*r,66+b*148,4-66*b**1.55+r*sin(a),cos(a)<0?-1:1,.88+.09*cos(a*8),rnd()<.042)
 }
 for(let [x,y] of [[-124,-99],[124,-99],[-124,54],[124,54]]){
   let score=p=>(x-p.x)**2+(p.y-y)**2+(p.z-105)**2
   targets.push(hot.reduce((a,b)=>score(a)<score(b)?a:b))
 }
 // Fill the interior with an irregular lattice inside the cortical envelope.
 const volume=[],fibres=[]
 let seed=807
 const random=()=>((seed=seed*16807%2147483647)/2147483647)
 for(let i=-7;i<=7;i++)for(let j=-5;j<=5;j++)for(let k=-8;k<=8;k++){
  const x=29*(i+.79*(random()-.5)),y=29*(j+.79*(random()-.5))-46,z=29*(k+.79*(random()-.5))
  if((x/172)**2+((y+46)/126)**2+(z/194)**2>=1)continue
  const p={x,y,z,side:Math.sign(x),variation:.7+.45*random()}
  const neighbors=[]
  for(const a of volume){
   const d=(a.x-x)**2+(a.y-y)**2+(a.z-z)**2
   if(d<47*47)neighbors.push([a,d])
  }
  neighbors.sort((a,b)=>a[1]-b[1]).slice(0,3).forEach(([a])=>fibres.push([a,p]))
  volume.push(p)
 }
 return {cloud,hot,links,targets,volume,fibres}
}
function brainScale(){return Math.min(w*(w<640?.88:.51),h*(w<640?.56:.71))/465}
// Centre the lens between connected cells on the visible surface.
function networkFrame(ay,by,ax,bx){
 const candidates=net.hot.map(p=>{
  const z=p.z*ay-p.x*by
  return {p,x:p.x*ay+p.z*by,y:p.y*ax+z*bx,z:z*ax-p.y*bx}
 })
 const score=a=>a.x*a.x+(a.y+36)**2-50*a.z
 const centre=candidates.reduce((a,b)=>score(a)<score(b)?a:b)
 const dist=a=>(a.x-centre.x)**2+(a.y-centre.y)**2+(a.z-centre.z)**2
 const region=candidates.sort((a,b)=>dist(a)-dist(b)).slice(0,24)
 const avg=k=>region.reduce((sum,p)=>sum+p[k],0)/region.length
 const x=avg('x'),y=avg('y'),z=avg('z')
 return {x,y,z}
}
// One camera for cortex, fibres and cell bodies. Distances are in model units.
function lens(travel,ay,by,ax,bx){
 const aim=ramp(0,.63,travel),f=framing||{x:0,y:0,z:0}
 const approach=Math.exp(-3.85*travel)
 const z=f.z-176+(2376-f.z)*approach
 const fraction=ramp(.54,1,travel)
 const sweep=ramp(1.7,7.3,t-pulse)-.5
 return {x:aim*(f.x*(1-fraction*.65)+sweep*49*fraction),
  y:aim*(f.y+(-46*ax-f.y)*fraction*.68+sin(sweep*4)*10*fraction),
  z,focal:465+1735*approach}
}
// Split the cubic at the moving card. Draw only the portion ahead of it.
function connector(x,y,dx,dy,f){
 const m=(x+dx)/2,b=1-f
 const u=x*b**3+3*m*f*b+dx*f**3,v=y*b*b*(1+2*f)+dy*f*f*(1+2*b)
 return [u,v,m+(dx-m)*f*f,y*b*b+dy*(1-b*b),m*b+dx*f,dy,dx,dy]
}
function brain(travel=0){
 const s=brainScale(),cx=w/2,cy=h*.425
 if(!flight&&!drag&&(tasks.length||t-pulse>8.65)&&t>spinAt&&!freeze&&!reduce&&!$('detail').open)phase+=Math.min(.06,t-net.prev||0)*.62
 net.prev=t
 const angle=yaw+.14*sin(phase),ay=cos(angle),by=sin(angle),ax=cos(tilt),bx=sin(tilt)
 ctx.save();ctx.translate(cx,cy);ctx.scale(s,s)
 light(ctx,0,0,282,'#4e23bc',.22)
 if(travel&&!framing)framing=networkFrame(ay,by,ax,bx)
 const cam=lens(travel,ay,by,ax,bx)
 const detail=ramp(.29,.64,travel)
 ctx.save();ctx.globalCompositeOperation="lighter"
 const halfW=W/s,halfH=H/s
 const inks=['#795be0','#ac7cff','#d8baff','#6185fa','#70b8ff','#b3dcff']
 for(let p of net.cloud){
   let x=p.x*ay+p.z*by,z=p.z*ay-p.x*by,y=p.y*ax+z*bx
   z=z*ax-p.y*bx
   const distance=cam.z-z,camera=cam.focal/Math.max(14,distance),depth=.5+z/505
   p.u=(x-cam.x)*camera;p.v=(y-cam.y)*camera;p.depth=depth
   p.visible=distance>14&&abs(p.u)<halfW+180&&abs(p.v)<halfH+180
   p.focus=ramp(14,68,distance)*(1-detail*ramp(35,145,abs(z-(framing?.z||0))))
   if(!p.visible||p.focus<.001)continue
   const v=depth*p.f,sz=Math.min(3.2,(.57+v*1.05)*Math.sqrt(camera))
   ctx.globalAlpha=Math.min(.94,.03+v*v*1.18)*p.focus
   ctx.fillStyle=inks[(p.side>0?3:0)+(v>.72?2:v>.46?1:0)]
   ctx.fillRect(p.u,p.v,sz,sz)
 }
 for(let side of [-1,1])for(let layer=0;layer<3;layer++){
  ctx.beginPath()
  for(let [p,q] of net.links){
   if(p.side!==side||Math.floor(p.depth*3)!==layer||(!p.visible&&!q.visible))continue
   if(Math.min(p.focus,q.focus)<.001)continue
   ctx.moveTo(p.u,p.v);ctx.lineTo(q.u,q.v)
  }
  ctx.globalAlpha=(1-detail)*[.06,.23,.48][layer];ctx.strokeStyle=side<0?'#ce95ff':'#8fcfff';ctx.lineWidth=.55+.19*layer;ctx.stroke()
 }
 if(detail>0)for(const [a,b] of net.links){
  if(!a.visible&&!b.visible)continue
  const alpha=detail*Math.min(a.focus,b.focus)*.46
  if(alpha>.005)fibre(a,b,detail,alpha,5)
 }
 for(let p of net.hot){
  if(!p.visible||p.focus<.01||p.depth<.32)continue
  const glow=p.glint*p.focus*(1-detail)*p.depth
  if(glow>.045)light(ctx,p.u,p.v,7+9*p.glint,p.side<0?'#ab70ff':'#60caff',glow*.84)
  ctx.fillStyle='#efeaff';ctx.globalAlpha=p.depth*p.focus;ctx.fillRect(p.u-1,p.v-1,2.1*p.depth+1,2.1*p.depth+1)
 }
 ctx.restore()
 if(travel>.25){
  for(const p of net.volume){
   const x=p.x*ay+p.z*by,z=p.z*ay-p.x*by,y=p.y*ax+z*bx
   const d=cam.z-(z*ax-p.y*bx),scale=cam.focal/Math.max(14,d)
   p.u=(x-cam.x)*scale;p.v=(y-cam.y)*scale
   p.size=scale*1.56*p.variation
   p.focus=ramp(14,50,d)*(1-ramp(66,153,d))
   p.visible=p.focus>.002&&abs(p.u)<halfW+140&&abs(p.v)<halfH+140
  }
  for(const [a,b] of net.fibres){
   if(!a.visible&&!b.visible)continue
   const alpha=Math.min(a.focus,b.focus)
   if(alpha>.005)fibre(a,b,1,alpha*.52,Math.min(a.size,b.size))
  }
  for(const p of net.volume)if(p.visible)neuron(p,p.size,p.focus)
 }
 ctx.restore()
 for(let i=0;i<points.length;i++){
 ctx.save()
 const alpha=entry(i)*(flight?.i===i?1-ramp(.15,.64,flight.p):1)
 ctx.globalAlpha=alpha
 let [x,y]=points[i],p=net.targets[slots[i]],dx=cx+p.u*s,dy=cy+p.v*s,col=prefs(tasks[i][0]).color
 const moving=flight?.i===i
 const f=moving?ramp(.04,.59,flight.p):0
 const [u,v,...curve]=connector(x,y,dx,dy,f)
 if(moving)flight.head=[u,v]
 if(f<1){
  ctx.beginPath();ctx.moveTo(u,v);ctx.bezierCurveTo(...curve);ctx.strokeStyle=col+'aa';ctx.lineWidth=1.5;ctx.stroke()
 }
 if(!moving){
  const [a,b]=connector(x,y,dx,dy,(t*.46+slots[i]*.24)%1)
  light(ctx,a,b,10,col,alpha)
 }
 light(ctx,dx,dy,23,col,alpha);light(ctx,dx,dy,7,'#ffffff',alpha);ctx.restore()
 }
}
function entry(i){return reduce?1:ramp(0,.38,t-entered[i])}
const positions=new WeakMap()
let held=null,arrange=true
function bound(x,y,bw,bh){
 const edge=(v,size,span)=>Math.max(size/2+2,Math.min(span-size/2-2,v))
 return [edge(x,bw,w),edge(y,bh,h)]
}
function bindCard(el,task){
 let press=null,moved=false
 el.onpointerdown=e=>{
  if(e.button!==0||held||flight)return
  halt();moved=false;held=el
  const [x,y]=points[nodes.indexOf(el)]
  press={id:e.pointerId,x,y,left:e.clientX,top:e.clientY,old:positions.get(task)}
  el.setPointerCapture(e.pointerId)
 }
 el.onpointermove=e=>{
  if(!press||press.id!==e.pointerId)return
  const dx=e.clientX-press.left,dy=e.clientY-press.top,d=Math.hypot(dx,dy)
  if(!moved&&d<6)return
  moved=true;el.classList.add('moving')
  // Fine motion around the grip, near one-to-one tracking on long drags.
  const gain=1-.57/(1+d/50)
  const [x,y]=bound(press.x+dx*gain,press.y+dy*gain,el.offsetWidth,el.offsetHeight)
  positions.set(task,[x/w,y/h])
 }
 function release(e){
  if(press?.id!==e.pointerId)return
  if(e.type==='pointercancel'){
   if(press.old)positions.set(task,press.old);else positions.delete(task)
  }
  el.classList.remove('moving')
  held=press=null
  if(moved)arrange=el
 }
 el.onpointerup=el.onlostpointercapture=el.onpointercancel=release
 el.addEventListener('click',e=>{if(moved&&e.detail){e.stopImmediatePropagation();e.preventDefault();moved=false}},true)
}
function place(){
 const narrow=w<640
 const cards=nodes.map((el,i)=>{
  const id=slots[i],bw=el.offsetWidth,bh=el.offsetHeight,side=id%2?1:-1,row=id<2?-1:1
  const [nx,ny]=positions.get(tasks[i])||[.5+side*(narrow?.245:.33),narrow?(row===-1?.085:.77):.42+row*.203]
  const [x,y]=bound(nx*w,ny*h,bw,bh)
  return {el,i,x,y,bw,bh}
 })
 if(arrange&&cards.length&&!held){
  const arena=$('arena'),fixed=[arena.querySelector('.launch')].map(b=>({
   x:b.classList.contains('launch')?w/2:b.offsetLeft+b.offsetWidth/2,y:b.offsetTop+b.offsetHeight/2,bw:b.offsetWidth,bh:b.offsetHeight
  }))
  for(const c of cards.slice().sort((a,b)=>Number(a.el===arrange)-Number(b.el===arrange))){
   const xs=[c.x],ys=[c.y]
   for(const b of fixed)for(const d of [-1,1]){
    xs.push(b.x+d*((b.bw+c.bw)/2+9));ys.push(b.y+d*((b.bh+c.bh)/2+9))
   }
   let best=Infinity,at
   for(const xx of xs)for(const yy of ys){
    const [x,y]=bound(xx,yy,c.bw,c.bh),dist=(x-c.x)**2+(y-c.y)**2
    if(dist>=best||fixed.some(b=>abs(x-b.x)<(b.bw+c.bw)/2+7&&abs(y-b.y)<(b.bh+c.bh)/2+7))continue
    best=dist;at=[x,y]
   }
   if(at&&best>0){
    if(!reduce&&c.el===arrange)c.el.animate([{translate:(c.x-at[0])+'px '+(c.y-at[1])+'px'},{translate:'0px 0px'}],{duration:175,easing:'ease-out'})
    ;[c.x,c.y]=at;positions.set(tasks[c.i],[c.x/w,c.y/h])
   }
   fixed.push(c)
  }
  arrange=false
 }
 points=cards.map(({el,i,x,y,bw,bh})=>{
  el.style.opacity=entry(i)
  el.style.transform='translate3d('+(x-bw/2)+'px,'+(y-bh/2)+'px,0)'
  el.classList.toggle('low',y>h*.8)
  return [x,y]
 })
}
let flight=null
const clampJ=x=>Math.max(0,Math.min(1,x)),easeJ=x=>x*x*(3-2*x)
function complete(i){
 const task=tasks[i]
 const goal=net.targets[slots[i]]
 const seen=new Set([goal]),branches=[]
 let frontier=[goal]
 for(let level=0;level<3;level++){
  const next=[]
  for(const a of frontier){
   const neighbors=net.links.filter(pair=>pair.includes(a)).map(([b,c])=>a===b?c:b)
   for(const b of neighbors.filter(b=>!seen.has(b)).slice(0,level===0?3:level===1?2:1)){
    seen.add(b);next.push(b);branches.push({a,b,level})
   }
  }
  frontier=next
 }
 flight={i,task,start:t,p:0,branches}
 framing=null
 $('arena').inert=true
 if(reduce)settle()
}
function settle(refresh=true){
 if(!flight)return
 const {task}=flight
 flight=null
 let idx=tasks.indexOf(task)
 if(idx>=0){tasks.splice(idx,1);passed++}
 if(refresh&&$('arena')){
  $('arena').inert=false
  render()
  if(!tasks.length)pulse=reduce?-10:t
 }
}
function assimilation(){
 const {i,p,task}=flight,el=nodes[i],col=prefs(task[0]).color
 const cx=w/2,cy=h*.425,s=brainScale()
 const dest=net.targets[slots[i]],dx=cx+dest.u*s,dy=cy+dest.v*s
 const [u,v]=flight.head
 el.style.opacity=1-ramp(.14,.46,p)
 el.style.transform='translate3d('+(u-el.offsetWidth/2)+'px,'+(v-el.offsetHeight/2)+'px,0) scale('+(1-.94*ramp(.04,.52,p))+')'
 ctx.save()
 ctx.globalCompositeOperation='lighter'
 const strength=ramp(.2,.41,p)*(1-ramp(.54,.66,p))
 // Keep the glow on the moving endpoint, with no trailing segment.
 light(ctx,u,v,20,col,strength*.82)
 light(ctx,u,v,6,'#f9f6ff',strength)
 const glow=ramp(.45,.6,p)*(1-ramp(.6,.9,p))
 light(ctx,dx,dy,37,col,.67*glow)
 light(ctx,dx,dy,10,'#edeaff',.72*glow)
 for(const {a,b,level} of flight.branches){
  const k=ramp(.55+level*.091,.72+level*.091,p)
  const power=(1-ramp(.76+level*.048,1,p))*(1-.18*level)
  if(!k||!power)continue
  const start=[cx+a.u*s,cy+a.v*s],end=[cx+(a.u+(b.u-a.u)*k)*s,cy+(a.v+(b.v-a.v)*k)*s]
  ctx.globalAlpha=power*.67
  line(ctx,start,end,col,1.55)
  light(ctx,...end,12,col,power*.62)
  light(ctx,...end,4,'#eeeaff',power*.56)
 }
 if(tasks.length===1){
  const alpha=1-ramp(.6,.99,p)
  $('arena').querySelector('.launch').style.opacity=alpha
 }
 ctx.restore()
}
let demoBack=null,framing=null
function preview(){
 if(!demoBack)demoBack={tasks,passed}
 tasks=[];passed=6;initBrain();replay()
}
function replay(){framing=null;pulse=t;freeze=false;spinAt=t+.15}
function leavePreview(){
 if(demoBack){({tasks,passed}=demoBack);demoBack=null;render()}
}
const ramp=(a,b,u)=>easeJ(clampJ((u-a)/(b-a)))
// Close-up detail is attached to the same 3D vertices and edges as the full brain.
function fibre(a,b,detail,alpha,scale){
 const x=a.u,y=a.v,dx=b.u-x,dy=b.v-y
 const bend=detail*.17*sin(a.x+b.y)
 const c=x+dx*.32-dy*bend,d=y+dy*.32+dx*bend
 const e=x+dx*.68+dy*bend,f=y+dy*.68-dx*bend
 const col=sin(a.y*.11+b.x*.04)>0?'#b18bff':'#76baff'
 ctx.strokeStyle=col
 ctx.beginPath();ctx.moveTo(x,y);ctx.bezierCurveTo(c,d,e,f,b.u,b.v)
 ctx.lineWidth=.85+scale*.046;ctx.globalAlpha=alpha;ctx.stroke()
 ctx.lineWidth=2+scale*.23;ctx.globalAlpha=alpha*.12;ctx.stroke()
 const k=(t*.36+abs(a.x*.31+b.z*.1))%1,r=1-k
 const u=x*r**3+3*k*r*(c*r+e*k)+b.u*k**3
 const v=y*r**3+3*k*r*(d*r+f*k)+b.v*k**3
 const pulse=alpha*detail*sin(Math.PI*k)
 light(ctx,u,v,12,col,pulse*.8);light(ctx,u,v,4,'#ffffff',pulse)
}
function neuron(p,zoom,alpha){
 const col=sin(p.x*.05+p.y*.08)>0?'#a878ff':'#63c4ff'
 const size=zoom*(.84+.18*sin(p.z))
 ctx.save();ctx.translate(p.u,p.v);ctx.rotate(p.x);ctx.scale(size,size)
 ctx.fillStyle=ctx.strokeStyle=col;ctx.lineCap='round'
 for(let i=0;i<7;i++){
  ctx.rotate(.898)
  const l=2.4+1.4*cos(i*2.7+p.y),b=.83*sin(i+p.z)
  ctx.globalAlpha=.58*alpha
  ctx.beginPath();ctx.moveTo(0,-.35);ctx.quadraticCurveTo(.8,.1,l,b)
  ctx.quadraticCurveTo(.65,.22,0,.35);ctx.fill()
  ctx.lineWidth=.052;ctx.beginPath();ctx.moveTo(l,b)
  ctx.quadraticCurveTo(l+.55,b*1.5,l+1.3,b-.42)
  ctx.moveTo(l*.7,b*.7);ctx.lineTo(l+.32,b+.78);ctx.stroke()
 }
 const beat=(.5+.5*cos(t*2+p.z))**3
 light(ctx,0,0,5,col,alpha*.45);light(ctx,0,0,2.1,col,alpha*.83)
 light(ctx,0,0,.68+.23*beat,'#fffaff',alpha)
 ctx.restore()
}
function immersion(){
 const q=reduce?9:t-pulse
 const travel=ramp(0,5.15,q)*(1-ramp(5.15,8.65,q))
 brain(travel)
 const msg=$('sat').querySelector('.finishText')
 const appear=ramp(8.16,8.97,q)
 msg.style.opacity=appear;msg.style.transform='translate(-50%,'+((1-appear)*14)+'px)';msg.inert=appear<.75
}

function tick(now){
 if(!$('jour'))return
 frame=requestAnimationFrame(tick)
 if(last&&now-last<15)return
 let dt=last?Math.min(.07,(now-last)/1000):0;last=now
 if(w!==$('arena').clientWidth&&Math.abs(w-$('arena').clientWidth)>1||Math.abs(h-$('arena').clientHeight)>1||W!==innerWidth)resize()
 if(!reduce&&!$('detail').open){t+=dt}
 ctx.clearRect(-X,-Y,W,H)
 for(let [x,y,s,a] of stars){let k=.5+.5*sin(t*(.2+s)+a);ctx.fillStyle='rgba(194,192,255,'+(.15+k*.6)+')';ctx.fillRect(x*W-X+7*cos(t*.18+a),y*H-Y+10*sin(t*.24+a),s*2,s*2)}
 if(flight){flight.p=clampJ((t-flight.start)/1.49);if(reduce||flight.p>=1)settle()}
 glide(dt);place();if(tasks.length)brain();else immersion();if(flight)assimilation()
}
return {preview,replay,today,reset,review,add,stop}
})()
function today(){dayDemo.today()}

function recallPicker(){
 const slider=$('memory'),output=$('result')
 function draw(){
  output.value=slider.value+' %'
  slider.setAttribute('aria-valuetext',output.value)
  slider.style.setProperty('--score',slider.value+'%')
 }
 slider.oninput=draw
 draw()
}
if(location.hash==='#curseurs')window.addEventListener('load',()=>dayDemo.review(0))

if(location.hash==='#immersion')window.addEventListener('load',()=>dayDemo.preview())

const noteDrafts=new Map()
function mountDailyNotes(){
 let session=0
 const date=new Date().toLocaleDateString('fr-FR')
 const root=document.createElement('section')
 root.id='insights'
 root.innerHTML='<small>APRÈS LES COURS</small><h2>À retenir aujourd’hui</h2><p>Qu’a précisé ton professeur ?</p><div id="coursePills"></div><form id="dailyNote"><div class="line"><select id="noteSubject" aria-label="Matière">'+options(0)+'</select><select id="noteChapter" aria-label="Chapitre"></select></div><div class="noteTypes"></div><textarea aria-label="Indication du professeur" maxlength="1200" placeholder="Ex. Au contrôle, il faudra savoir factoriser sans calculatrice."></textarea><div class="line"><button type="button" class="choice" id="removeNote">Supprimer</button><span role="status"></span><button class="primary">Enregistrer</button></div></form><p>Démo · Notes enregistrées sur ce navigateur uniquement. Aucun envoi à une IA.</p>'
 $('view').append(root)
 const m=$('noteSubject'),k=$('noteChapter'),form=$('dailyNote'),field=form.querySelector('textarea'),status=form.querySelector('[role=status]')
 const tags=['Au contrôle','Compétence importante','Autre précision']
 const key=()=>[date,m.value,session,k.value,form.kind.value].join('-')
 const fill=()=>{
   const saved=readNotes()[key()]
   field.value=noteDrafts.get(key())??saved?.text??''
   status.textContent=noteDrafts.has(key())?'Brouillon':saved?'Déjà enregistré':''
   $('removeNote').hidden=!saved
   root.querySelectorAll('#coursePills button').forEach(b=>b.setAttribute('aria-pressed',String(b.value===m.value&&+b.dataset.session===session)))
 }
 form.querySelector('.noteTypes').innerHTML=tags.map((tag,i)=>'<label><input type="radio" name="kind" value="'+i+'" '+(i?'':'checked')+'><span>'+tag+'</span></label>').join('')
 const change=()=>{
  k.innerHTML=lessons[+m.value].map((t,index)=>'<option value="'+index+'" '+(index===2?'selected':'')+'>'+t+'</option>').join('')
  fill()
 }
 const d=(new Date().getDay()+6)%7
 const list=[[4,0,9,1,3],[5,3,8,0],[6,2,6],[1,0,8],[1,5,7],[],[]][d]
 $('coursePills').innerHTML=list.map((i,n)=>{const a=list.slice(0,n).filter(v=>v===i).length;return '<button type="button" data-session="'+a+'" value="'+i+'">'+drawing(i)+courses[i][0]+(list.indexOf(i)!==list.lastIndexOf(i)?' · '+(a+1):'')+'</button>'}).join('')
 $('coursePills').onclick=e=>{const b=e.target.closest('button');if(b){m.value=b.value;m.dispatchEvent(new Event('change'));session=+b.dataset.session;fill()}}
 if(!list.length)$('coursePills').textContent='Pas de cours prévu. Tu peux choisir une matière ci-dessous.'
 m.value=String(list[0]??0)
 m.onchange=()=>{session=0;change()};k.onchange=fill;form.querySelector('.noteTypes').onchange=fill
 field.oninput=()=>{noteDrafts.set(key(),field.value);status.textContent='Brouillon'}
 const save=remove=>{
  const notes=readNotes()
  if(remove)delete notes[key()]
  else if(field.value.trim())notes[key()]={m:+m.value,k:+k.value,year:'2026',date,kind:tags[form.kind.value],text:field.value.trim()}
  else {status.textContent='Écris une indication.';field.focus();return}
  try{localStorage.memoraCourseNotes=JSON.stringify(notes);noteDrafts.delete(key());fill();status.textContent=remove?'Supprimé':'Enregistré dans Mes cours'}catch{status.textContent='Stockage indisponible'}
 }
 form.onsubmit=e=>{e.preventDefault();save(false)}
 $('removeNote').onclick=()=>save(true)
 change();subjectPicker(m)
}
