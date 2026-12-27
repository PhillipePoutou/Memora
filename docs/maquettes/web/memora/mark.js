function art(){
 const canvas=document.createElement('canvas'),img=new Image()
 canvas.width=canvas.height=1024
 canvas.ready=new Promise(resolve=>{
  img.onload=()=>{canvas.getContext('2d').drawImage(img,0,0,1024,1024);resolve(true)}
  img.onerror=()=>{canvas.getContext('2d').drawImage(originalViolet(),0,0);resolve(false)}
 })
 img.src='indigo.svg'
 return canvas
}
function originalViolet(){
let el=document.createElement('canvas');el.width=el.height=1024;let c=el.getContext('2d');c.scale(4,4);
function grad(x,y,u,v,...a){let g=c.createLinearGradient(x,y,u,v);a.forEach((s,j)=>g.addColorStop(j/(a.length-1),s));return g}
function glow(x,y,r,...a){let g=c.createRadialGradient(x,y,0,x,y,r);a.forEach((s,j)=>g.addColorStop(j/(a.length-1),s));return g}
function draw(path,col,w=0){if(typeof path==='string')path=new Path2D(path);if(w){c.strokeStyle=col;c.lineWidth=w;c.stroke(path)}else{c.fillStyle=col;c.fill(path)}}
function oval(x,y,a,b,col,t=0){let p=new Path2D();p.ellipse(x,y,a,b,t,0,Math.PI*2);draw(p,col)}
let shape=new Path2D('M128 3 C183 3 210 2 232 24 C254 46 253 73 253 128 C253 183 254 210 232 232 C210 254 183 253 128 253 C73 253 46 254 24 232 C2 210 3 183 3 128 C3 73 2 46 24 24 C46 2 73 3 128 3Z')
c.clip(shape)
draw(shape,grad(60,0,180,254,'#c485ff','#9631ef','#7009cc','#420078'))
function haze(x,y,r,col){oval(x,y,r,r,glow(x,y,r,col,col.slice(0,7)+'00'))}
haze(5,170,155,'#e7acff9a');haze(215,20,170,'#f8cbff77');haze(220,247,114,'#a843ffac')
draw(shape,grad(0,0,60,254,'#ffffffcd','#fff1','#fff0','#f4acff99'),6)
const body=new Path2D('M47 132 C47 107 62 96 76 81 C99 55 123 34 154 47 C187 60 214 103 211 137 C209 165 186 172 162 191 C134 214 95 219 71 195 C57 182 47 157 47 132 Z')
function pearl(x,y,r){
oval(x,y,r,r,glow(x-r*.41,y-r*.56,r*1.6,'#fff','#eac3ff','#b15af8','#6911b7'))
oval(x-r*.36,y-r*.55,r*.29,r*.13,'#fff9',-.55)}
pearl(64,78,22);pearl(188,178,25)
c.save();c.shadowColor='#35006294';c.shadowBlur=66;c.shadowOffsetY=42
draw(body,grad(90,45,158,210,'#f5dfff','#c37aff','#9d3df8','#7513c9','#530091'));c.restore()
c.save();c.clip(body)
haze(101,76,80,'#f8e6ffba');haze(181,183,68,'#ed88ffba')
draw(body,grad(60,64,200,192,'#ffffffdd','#f8ceff33','#f3b4ffb0'),6)
draw('M65 107Q120 28 158 52Q134 48 110 86Q86 111 65 107','#ffffff26')
c.restore()
c.lineCap='round'
c.shadowColor='#60109377';c.shadowBlur=12;c.shadowOffsetY=5
for(let x of [98,157])oval(x,129,7.8,15.3,'white')
draw('M114 147 Q127 161 141 147','white',7.5)
c.shadowColor='transparent'
oval(188,92,29,29,glow(180,79,44,'#ffffff72','#f6ddff1c','#fbe5ff94'))
let p=new Path2D();p.arc(188,92,29,0,Math.PI*2);draw(p,grad(166,70,200,119,'#fff','#fff3','#fffd'),1.8)
oval(176,74,7,3,'#fffd',-.64)
return el}
function showIcon(){
$('mark').replaceChildren(art())
$('selection').textContent='Écho · Indigo'
$('marks').replaceChildren(...[200,76,40].map(n=>{let b=document.createElement('div'),icon=art();icon.style.width='min('+n+'px,'+(n===200?42:n===76?16:9)+'vw)';icon.setAttribute('aria-label','Écho Indigo');b.append(icon);return b}))
}
async function downloadMark(){const canvas=art();const ok=await canvas.ready;let a=document.createElement('a');a.href=canvas.toDataURL();a.download=ok?'Memora-Echo-Indigo.png':'Memora-Echo-Violet.png';a.click()}
