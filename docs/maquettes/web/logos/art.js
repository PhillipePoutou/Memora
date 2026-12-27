function art(i){
let el=document.createElement('canvas');el.width=el.height=1024;let c=el.getContext('2d');c.scale(4,4);
function grad(x,y,u,v,...a){let g=c.createLinearGradient(x,y,u,v);a.forEach((s,j)=>g.addColorStop(j/(a.length-1),s));return g}
function glow(x,y,r,...a){let g=c.createRadialGradient(x,y,0,x,y,r);a.forEach((s,j)=>g.addColorStop(j/(a.length-1),s));return g}
function draw(path,col,w=0){if(typeof path==='string')path=new Path2D(path);if(w){c.strokeStyle=col;c.lineWidth=w;c.stroke(path)}else{c.fillStyle=col;c.fill(path)}}
function oval(x,y,a,b,col,t=0){let p=new Path2D();p.ellipse(x,y,a,b,t,0,Math.PI*2);draw(p,col)}
let shape=new Path2D('M128 3 C183 3 210 2 232 24 C254 46 253 73 253 128 C253 183 254 210 232 232 C210 254 183 253 128 253 C73 253 46 254 24 232 C2 210 3 183 3 128 C3 73 2 46 24 24 C46 2 73 3 128 3Z')
let colors=logos[i][4].split(" ");
draw(shape,grad(20,0,203,260,...colors));c.save();c.clip(shape);oval(72,10,212,190,glow(74,0,180,'#ffffff4d','#ffffff00'));draw(shape,grad(45,0,170,253,'#ffffff99','#ffffff03','#30184524'),5);
c.lineCap=c.lineJoin='round'
const milk=grad(60,55,180,210,'#ffffff','#ebeeff','#c6a9ff'),ice=grad(65,65,161,190,'#fff','#9ffaff','#579eff'),pink=grad(90,65,164,203,'#fff','#efd8ff','#de8bff')
function mirror(fn){for(let k=0;k<2;k++){c.save();if(k){c.translate(256,0);c.scale(-1,1)}fn(k);c.restore()}}
function card(x,y,w,h,r,col){let p=new Path2D();p.roundRect(x,y,w,h,r);draw(p,col)}
if(i===0){
draw('M33 176 L62 75 Q68 53 89 65 L100 84 L70 182 C63 207 26 201 33 176',grad(59,69,69,192,'#5552c4','#9ce6ff','#f4ffff'))
draw('M165 87 L186 67 Q194 67 198 82 L223 174 C230 199 193 207 186 183Z',grad(168,80,209,196,'#5933bc','#ad86ff','#ffcaff'))
draw('M61 79 C65 57 86 53 99 72 L128 118 L158 72 C170 54 192 57 197 80 L205 109 Q194 85 180 106 L145 161 Q128 185 111 161 L76 106 Q63 86 53 109Z',grad(60,60,182,156,'#fff','#e8faff','#a6afff'))
}
if(i===1){
mirror(k=>{
let col=k?pink:ice
draw('M119 67 C119 33 72 35 73 71 C51 72 38 95 51 115 C33 125 35 156 56 164 C53 193 83 206 96 197 C108 210 119 197 119 184Z',col)
draw('M74 66 Q74 91 91 92 M47 116 Q69 108 80 125 L80 145 M56 166 Q68 152 81 153 L98 153 M119 112 L101 125',k?'#5530b1':'#274eb4',9)
oval(91,92,7,7,k?'#5530b1':'#274eb4');oval(98,153,7,7,k?'#5530b1':'#274eb4')
})
}
if(i===2){
c.save();c.translate(116,124);c.rotate(-.25);card(-72,-68,125,146,23,grad(-62,-60,30,60,'#a4efff','#657eff'));c.restore()
c.save();c.translate(135,130);c.rotate(-.09);card(-69,-77,137,154,23,grad(-43,-70,50,80,'#f9c9ff','#a776ff'));c.restore()
c.translate(147,131);c.rotate(.115);card(-65,-76,130,152,23,milk)
draw('M-16 -39 H29 M12 -37 V9 C12 49 -29 48 -33 25','#5933cd',18)
}
if(i===3){
mirror(k=>{
draw('M124 197 Q95 170 44 175 Q34 176 34 164 V84 Q34 78 44 78 L111 104Z',k?'#aa86fc':'#59baff')
draw('M123 185 Q96 154 56 155 Q50 155 50 146 V55 Q51 47 60 49 Q99 51 123 85Z',k?pink:ice)
draw('M123 85 L85 62 Q110 68 123 85',milk)
})
}
if(i===4){
for(let j=0;j<5;j++){let h=[58,124,80,154,98][j],x=42+j*36,y=128-h/2
card(x,y,27,h,14,grad(x,y,x+12,y+h,'#fff',['#9beaff','#63caff','#b1afff','#b98aff','#f0acff'][j]))}
}
if(i===5){
draw('M62 144 Q56 125 65 103 C77 70 119 49 160 66 Q177 73 188 89',ice,22)
draw('M194 55 L202 99 Q204 108 195 108 L150 110 Q140 110 147 101 L184 54 Q191 45 194 55',ice)
draw('M196 132 C193 185 134 214 91 187 L65 166',pink,22)
draw('M63 200 L51 157 Q49 148 58 147 L102 141 Q112 140 106 150 L73 202 Q66 210 63 200',pink)
draw('M100 126 L121 146 L157 106','#fff',15)
}
c.restore();return el}
