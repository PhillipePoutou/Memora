const canvas=$('figure'),c=canvas.getContext('2d')
let last=0,growth=3,px=0,py=0
$('scene').onpointermove=e=>{let b=canvas.getBoundingClientRect();px=(e.clientX-b.left)/b.width-.5;py=(e.clientY-b.top)/b.height-.5}
$('scene').onpointerleave=()=>px=py=0
$('echoMenu')?.addEventListener('toggle',e=>{if(e.newState==='open')celebrate=clock})
function fill(g,colors){colors.forEach((v,i)=>g.addColorStop(i/(colors.length-1),v));return g}
function ellipse(x,y,a,b,color,r=0){c.beginPath();c.ellipse(x,y,a,b,r,0,Math.PI*2);c.fillStyle=color;c.fill()}
const palettes=[['#c0faff','#45caff','#476cf8','#3924ce','#241169','#8250f7'],['#ffe9ff','#cd93ff','#8d4af7','#511ada','#2d0b85','#978aff'],['#fff7e6','#ffdb95','#ff9a53','#fa6579','#ae4cbb','#fd99ec']]
function ball(x,y,r,k){let g=fill(c.createRadialGradient(x-.43*r,y-.58*r,0,x,y,r),palettes[k]);ellipse(x,y,r,r,g);ellipse(x-.35*r,y-.71*r,.3*r,.095*r,'#ffffff3c',-.42)}
function glass(x,y,r){c.save();c.translate(x,y);c.scale(r,r)
let g=c.createRadialGradient(.1,.04,.16,0,0,1);[ [0,'#c7e9ff08'],[.58,'#aa8fff33'],[.85,'#d9faff7a'],[.94,'#ffffffde'],[1,'#957aff90']].forEach(([p,v])=>g.addColorStop(p,v));ellipse(0,0,1,1,g)
ellipse(-.25,-.68,.54,.19,fill(c.createLinearGradient(-.6,-.9,.18,-.5),['#ffffffea','#ffffff19']),-.4);ellipse(.48,.69,.32,.053,'#fff9',-.58);ellipse(-.78,-.31,.048,.095,'#fffc',.37);c.restore()}
function renderFrame(t){
requestAnimationFrame(renderFrame);if(t-last<24)return
let dt=Math.min(.05,(t-last)/1000);last=t
if(!paused)clock+=dt
growth=paused?stage:growth+(stage-growth)*(1-Math.exp(-dt*5))
let s=growth/7,a=clock,joy=paused?0:Math.max(0,1-(a-celebrate)/1.2),jump=joy*Math.sin(joy*Math.PI*2)*22
c.clearRect(0,0,720,600);c.save();c.translate(360,291+11*Math.sin(a*1.65)+jump);c.scale(.79+.22*s,.79+.22*s)
function tube(mirror,scale){c.save();c.scale(mirror,1);c.rotate(.12*Math.sin(a*1.8));for(let i=0;i<90;i++){let u=i/90,x=65+133*Math.sin(u*2.15),y=66-u*229+22*Math.sin(5*u+a);let r=scale*(24+22*Math.sin(u*3.1));let g=fill(c.createLinearGradient(x-r,y-r,x+r,y+r),['#9be9ff','#8b55ff','#4822c5','#ac80ff']);ellipse(x,y,r,r,g)}c.restore()}
if(s>.12)tube(1,Math.min(1,(s-.12)*3));if(s>.5)tube(-1,(s-.5)*2)
ball(-126,-98+Math.sin(a)*8,36+50*s,1);ball(125,68,47+30*s,0)
glass(-110,-80,112+8*Math.cos(a));ball(-195,-147,18+14*s,0)
if(s>.35)ball(214,-134+10*Math.cos(a),Math.min(28,(s-.35)*110),2)
c.save();c.rotate(.075*Math.sin(a));let path=new Path2D()
for(let i=0;i<=200;i++){let u=i*Math.PI/100,r=157+14*Math.sin(3*u+a*1.5)+9*Math.cos(4*u-.7*a)+s*9*Math.sin(5*u+a);path.lineTo(Math.cos(u)*r*1.065,Math.sin(u)*r)}
path.closePath();c.save();c.clip(path)
let g=fill(c.createRadialGradient(-68,-116,0,0,0,188),['#bdeeff','#689fff','#6952fb','#4820d7','#200769','#984dff']);c.fillStyle=g;c.fillRect(-220,-220,440,440)
function light(x,y,r,col){let g=c.createRadialGradient(x,y,0,x,y,r);g.addColorStop(0,col);g.addColorStop(1,col.slice(0,7)+'00');ellipse(x,y,r,r,g)}
light(114,-94,165,'#e981ffdc');light(-136,65,112,'#23ddffb0');light(52,163,105,'#cf66ffbe');light(-60,-133,62,'#e9ffffbc');c.restore()
c.strokeStyle='#ffffff45';c.lineWidth=2;c.stroke(path)
c.translate(px*35,py*27);let blink=paused?1:Math.max(.09,Math.min(1,Math.abs((a%4)-2)*11))
for(let k of [-1,1]){if(done<4)ellipse(42*k,1,10,23*blink,"white");else{c.beginPath();c.moveTo(42*k-15,4);c.quadraticCurveTo(42*k,-25,42*k+15,4);c.lineWidth=8;c.strokeStyle="white";c.lineCap="round";c.stroke()}if(done>=2)light(66*k,21,30,"#ff78cfc0")}
let w=12+done*5;c.beginPath();c.moveTo(-w,31);c.quadraticCurveTo(0,33+done*12+joy*10,w,31);c.lineWidth=6;c.lineCap="round";c.strokeStyle="white";c.stroke();if(done>=3){c.fillStyle="white";c.fill()}c.restore()
ball(-141,105+5*Math.sin(a),40,1);glass(141+8*Math.cos(a),-48+14*Math.sin(a),72+15*s)
if(s>.2)glass(-204,56+15*Math.cos(a),Math.min(41,(s-.2)*142));if(s>.56)ball(192,104+13*Math.sin(a),Math.min(28,(s-.56)*100),0)
if(s>.8){glass(61,-182,54*(s-.8)*5);ball(-84,158,24*(s-.8)*5,2)}
c.restore()}
requestAnimationFrame(renderFrame)
