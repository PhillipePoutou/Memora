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
 button.title=motion?'Mettre les animations en pause':'Animer le paysage'
 button.setAttribute('aria-label',button.title)
 button.innerHTML='<svg width="20" height="20" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">'+(motion?'<rect x="5" y="4" width="5" height="16" rx="1.5"/><rect x="14" y="4" width="5" height="16" rx="1.5"/>':'<path d="M5 3L21 12L5 21Z"/>')+'</svg>'
}
function sunrise(area){
const canvas=area.querySelector('#dawn'),c=canvas.getContext('2d')
function paint(){
 const W=area.clientWidth,H=area.clientHeight,D=Math.min(2,devicePixelRatio)
 canvas.width=W*D;canvas.height=H*D;c.scale(D,D)
 let state=39,rand=()=> (state=state*16807%2147483647)/2147483647
 let x=W*(W<630?.79:.724),y=H*.423,r=Math.min(W*.174,H*.294)
 const grad=(g,...cols)=>{cols.forEach((v,i)=>g.addColorStop(i/(cols.length-1),v));return g}
 function glow(a,b,w,h,...cols){c.save();c.translate(a,b);c.scale(w,h);c.fillStyle=grad(c.createRadialGradient(0,0,0,0,0,1),...cols);c.fillRect(-1,-1,2,2);c.restore()}
 c.fillStyle=grad(c.createLinearGradient(0,0,0,H),'#0c1025','#252457','#705a99','#fb9898','#ffc08e');c.fillRect(0,0,W,H)
 glow(x,H*.77,W*.74,H*.64,'#fff6b8','#ff976ab3','#ed61af47','#fbb9ff00')
 for(let i=0;i<1100;i++){let a=rand()*W,b=rand()*H*.71,z=rand()**7;c.fillStyle='rgba(255,244,238,'+(.18+rand()*.65)+')';c.fillRect(a,b,.6+z,.6+z);if(z>.94)glow(a,b,5,5,'#fff9','#fff0')}
 c.save();c.translate(x,y);c.rotate(-.29)
 function rings(front){
 for(let i=0;i<520;i++){
 let k=1.28+i/520*.84;if(k>1.82&&k<1.88||k>1.49&&k<1.51)continue
 c.beginPath();c.ellipse(0,0,k*r,.165*k*r,0,front?0:Math.PI,front?Math.PI:Math.PI*2)
 c.strokeStyle='rgba(255,220,192,'+(.04+rand()*.24)*(k>1.9?.26:1)*(.64+.36*Math.sin(70*k))+')';c.lineWidth=.55;c.stroke()
 }}
 rings(false)
 c.save();c.beginPath();c.arc(0,0,r,0,Math.PI*2);c.clip()
 c.fillStyle=grad(c.createLinearGradient(0,-r,0,r),'#514677','#a47498','#f9a077','#ffe8ac');c.fillRect(-r,-r,r*2,r*2)
 for(let i=0;i<900;i++){let k=rand()*2-1;c.beginPath();c.moveTo(-r,k*r);c.quadraticCurveTo(0,(k+.2)*r,r,k*r);c.strokeStyle=rand()>.42?'#ffdcb715':'#4b164613';c.lineWidth=.15+rand()**8*7;c.stroke()}
 glow(-r*.36,-r*.48,r*1.72,r*1.72,'#161438','#28204bf5','#382156d9','#66196358','#ff989800')
 c.restore();rings(true);c.restore()
 glow(x+r*.68,y+r*.73,r*.94,r*.7,'#ffb17166','#ff9f5500')
 glow(W*.61,H*.73,W*.28,H*.17,'#ffeed999','#ff9d5900')
 // Successive ridgelines with receding atmospheric perspective
 let colors=['#b76587','#894875','#5a3969','#372953','#221e42','#161831','#101126']
 colors.forEach((col,i)=>{
 let nodes=[rand(),rand(),rand(),rand(),rand(),rand(),rand(),rand(),rand()]
 for(let n=0;n<9;n++){let next=[];for(let j=1;j<nodes.length;j++)next.push(nodes[j-1],(nodes[j-1]+nodes[j])/2+(rand()-.5)*.49**(n*.79));next.push(nodes.at(-1));nodes=next}
 c.beginPath();c.moveTo(0,H)
 nodes.forEach((v,j)=>{let a=j/(nodes.length-1),edge=Math.abs(a-.61)
 c.lineTo(a*W,H*(.705+.05*i+.102*v-edge*(.49+.12*Math.sin(i))+.048*Math.sin(a*10+i)))})
 c.lineTo(W,H);c.closePath();c.fillStyle=col;c.fill()
 })
 c.fillStyle=grad(c.createLinearGradient(0,0,W*.78,0),'#101127f5','#101127c9','#10112745','#10112700');c.fillRect(0,0,W,H)
 c.fillStyle=grad(c.createLinearGradient(0,H*.74,0,H),'#10112600','#101126');c.fillRect(0,H*.74,W,H*.26)
 let data=c.getImageData(0,0,canvas.width,canvas.height),p=data.data
 for(let i=0;i<p.length;i+=4){let z=8*(rand()-.5);p[i]+=z;p[i+1]+=z;p[i+2]+=z}
 c.putImageData(data,0,0)
}
resizeSpaceObserver=new ResizeObserver(paint);resizeSpaceObserver.observe(area);paint()
}
let resizeSpaceObserver
