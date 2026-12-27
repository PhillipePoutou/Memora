const themes=[
['Orbite','Galaxie','#e2d9ff','#b3a1ff','#4814ab45','Une planète et son anneau pour évoquer le retour régulier des révisions.'],
['Sommet','Nature','#d7faee','#91dbc8','#075e5550','Deux sommets dessinent le M de Memora. Chaque palier rapproche du prochain.'],
['Éclosion','Abstrait','#fff0d6','#ffc299','#a74a1645','Une rosace de pétales translucides qui se déploie à chaque rappel.'],
['Comète','Galaxie','#cbdfff','#8eb9fa','#12329466','Une étoile file sur un ciel de nuit, suivie de trois traînées lumineuses.'],
['Infini','Abstrait','#ffe3f2','#e8a9d8','#9a277c45','Un ruban continu qui relie apprentissage et entretien de la mémoire.'],
['Canopée','Nature','#ecf5cc','#b7d883','#3d661646','Des feuilles qui s’ouvrent comme les pages d’un livre.'],
['Éclipse','Galaxie','#ffdbd9','#efa5c6','#78145060','Une étoile se lève au bord d’une lune. Un rappel fait ressurgir un souvenir.'],
['Pulsar','Galaxie','#d4f8ff','#7bd0ea','#00316655','Deux orbites se croisent autour d’un noyau lumineux, comme deux notions qui se rejoignent.'],
['Perséide','Galaxie','#e1d6ff','#ac9aec','#42168d66','Une étoile filante trace le M de Memora dans le ciel.'],
['Spirale','Galaxie','#c6d9ff','#9399ff','#25159055','Deux bras de lumière tournent autour d’une étoile, comme les retours successifs sur un chapitre.']
];
function art(i){
let el=document.createElement('canvas');el.width=el.height=1024;let c=el.getContext('2d');c.scale(4,4);
function grad(x,y,u,v,...a){let g=c.createLinearGradient(x,y,u,v);a.forEach((s,j)=>g.addColorStop(j/(a.length-1),s));return g}
function glow(x,y,r,...a){let g=c.createRadialGradient(x,y,0,x,y,r);a.forEach((s,j)=>g.addColorStop(j/(a.length-1),s));return g}
function draw(path,col,w=0){if(typeof path==='string')path=new Path2D(path);if(w){c.strokeStyle=col;c.lineWidth=w;c.stroke(path)}else{c.fillStyle=col;c.fill(path)}}
function oval(x,y,a,b,col,t=0){let p=new Path2D();p.ellipse(x,y,a,b,t,0,Math.PI*2);draw(p,col)}
function star(x,y,r,col){c.save();c.translate(x,y);c.scale(r,r);draw('M0 -1 C .14 -.27 .25 -.14 1 0 C.25 .14 .14 .27 0 1 C-.14 .27 -.25 .14 -1 0 C-.25 -.14 -.14 -.27 0 -1',col);c.restore()}
let shape=new Path2D('M128 3 C183 3 210 2 232 24 C254 46 253 73 253 128 C253 183 254 210 232 232 C210 254 183 253 128 253 C73 253 46 254 24 232 C2 210 3 183 3 128 C3 73 2 46 24 24 C46 2 73 3 128 3Z')
let colors=[['#bea1ff','#8550fb','#5422dc','#2c0c99'],['#72e5c7','#16ad9a','#05716f','#033e4d'],['#fffdf9','#fff9ec','#ffebda','#ffd5bd'],['#315bd8','#132e98','#0b1555','#080c38'],['#ffaccf','#fa62a3','#cc2e8a','#88146c'],['#f5ffd6','#e9fdb9','#d3f493','#acd573'],['#bc4e96','#602163','#271344','#100e32'],['#1cbdd1','#05649c','#0c3283','#041454'],['#9856ff','#632adc','#351299','#210962'],['#456bf4','#2932b7','#180d72','#10083e']][i];
draw(shape,grad(20,0,203,260,...colors));c.save();c.clip(shape);oval(72,10,212,190,glow(74,0,180,'#ffffff4d','#ffffff00'));draw(shape,grad(45,0,170,253,'#ffffff99','#ffffff03','#30184524'),5);
if(i===0){
let tilt=-.45;
oval(128,142,78,78,glow(128,142,78,'#30118999','#4712ae00'))
c.save();c.translate(128,133);c.rotate(tilt);
let p=new Path2D();p.ellipse(0,0,105,34,0,Math.PI,2*Math.PI);draw(p,grad(-105,0,105,0,'#fcfaff','#ddd4ff','#f4eaff'),10);c.restore();
oval(128,131,69,69,glow(97,82,125,'#ffffff','#ede7ff','#bca4ff','#9770f8','#7340e8'));
draw('M64 157 Q141 165 195 116 Q205 177 144 197 Q92 209 64 157','#5526cb27')
c.save();c.translate(128,133);c.rotate(tilt);let q=new Path2D();q.ellipse(0,0,105,34,0,0,Math.PI);c.shadowColor='#4921a9aa';c.shadowBlur=23;c.shadowOffsetY=14;draw(q,'#fffaff',11);c.restore();
star(189,55,22,'white');star(58,90,10,'#f8f6ff');star(179,197,9,'#ebdfff');oval(157,41,3,3,'#fff');oval(59,196,3,3,'#eadeff');
}else if(i===1){
oval(131,72,25,25,grad(121,49,135,99,'#ffffcd','#ffe589'));
c.lineJoin='round';draw('M22 179 L79 80 Q88 63 100 80 L162 181 Q134 203 111 173 L88 135 L64 175 Q48 201 22 179',grad(83,76,108,194,'#fff','#c8ffec','#7ae7d5'));
draw('M87 136 L110 173 Q125 199 159 181 L129 128 L107 104Z',grad(108,124,134,166,'#53bca8','#09897e'));
draw('M90 148 L150 79 Q163 64 174 83 L232 181 Q210 200 191 182 L161 134 L121 182 Q108 196 89 179 L80 163Z',grad(153,81,170,192,'#fcfff2','#d9ffed','#8ceccf'));
draw('M23 179 Q49 200 66 172 L87 136 L110 173 Q112 180 121 182 Q97 202 75 174 Q52 209 23 179',grad(26,158,120,190,'#b3ffea','#86ddca'));
}else if(i===2){
c.save();c.translate(128,128);for(let n=0;n<12;n++){c.rotate(Math.PI/6);let path='M0 0 C-38 -19 -44 -78 -12 -88 C13 -97 36 -72 23 -41 Q18 -23 0 0';draw(path,grad(-28,-83,27,-10,'#ffb344e6','#ff7519e0','#f4370dbe','#ec361270'))}c.restore();star(128,128,26,'#fff8df');
}else if(i===3){
for(let [x,y,r] of [[61,68,6],[181,43,3],[206,161,9],[88,45,2],[49,121,3],[152,192,3],[185,212,2],[54,197,6]])star(x,y,r,'#c9eeff');
draw('M25 181 Q76 154 126 78 L169 109 Q97 180 25 181',grad(33,183,148,88,'#4974ff00','#3c84ff','#74eeff'));
draw('M29 211 Q112 176 151 97 L182 125 Q112 203 29 211',grad(32,209,162,100,'#7975ff10','#9588ff','#bff8ff'));
draw('M58 226 Q149 194 171 119 L193 131 Q159 205 58 226',grad(82,221,166,149,'#df8aff00','#c783ff','#ffd9ff'));
c.shadowColor='#95ddff';c.shadowBlur=48;star(164,96,63,'#fff');c.shadowBlur=0;star(106,99,13,'#fff');star(178,168,13,'#fff');
}else if(i===4){
c.lineCap='round';draw('M128 128 C104 98 88 71 60 93 C26 119 48 195 94 166 C111 156 138 110 157 93 C200 56 232 127 203 159 Q170 196 128 128',grad(36,86,215,166,'#ffdfce','#fff6f0','#c8a9ff','#8560f8'),32);
draw('M96 165 C113 151 143 101 157 93',grad(94,159,153,95,'#fce5ff','#b09bf6','#b798fc'),32);
draw('M90 91 C119 105 145 185 183 171',grad(99,98,173,170,'#fff6f0','#fff3ea','#ffe4f9'),32);
}else if(i===5){
oval(128,83,37,37,grad(119,47,137,119,'#ffb83b','#ffe772'))
draw('M128 202 C54 196 31 151 35 81 C102 86 136 120 128 202',grad(48,86,131,192,'#79ce42','#178967','#095339'));
draw('M128 202 C201 196 225 151 221 81 C154 86 120 120 128 202',grad(213,86,137,200,'#55bc49','#008262','#084d39'));
draw('M128 202 Q83 138 26 132 Q43 202 128 202',grad(29,134,130,202,'#37aa66','#025b42'));
draw('M128 202 Q173 138 230 132 Q213 202 128 202',grad(218,134,130,202,'#228e4d','#054638'));
draw('M128 204 Q118 169 79 133 Q119 158 128 179 Q142 153 177 133 Q142 164 128 204','#dfffae')
}

if(i>=6){
for(let [x,y,r] of [[48,78,6],[203,172,8],[73,204,4],[178,39,4],[38,147,2],[118,32,2],[224,98,2],[153,220,3]])star(x,y,r,'#ffffffcd')
}
if(i===6){
oval(128,130,113,113,glow(128,130,113,'#ffec82','#ffb33a','#ff6f7888','#f13a8400'));
oval(128,130,77,77,grad(95,65,161,205,'#fffdec','#ffbe65','#ff4e97'));
oval(139,121,73,73,glow(173,88,123,'#100d32','#24103f','#782356'));
c.shadowColor='#ffad52';c.shadowBlur=42;star(74,76,37,'white');c.shadowBlur=0;star(165,126,14,'#ffd7af')
}
if(i===7){
for(let t of [-.78,.78]){
let ring=new Path2D();ring.ellipse(128,128,100,38,t,0,Math.PI*2);draw(ring,grad(60,50,195,205,'white','#89ffff','#69adff'),9)}
oval(128,128,36,36,glow(116,110,56,'white','#a2fffe','#35a9ed','#4251c9'));
oval(57,198,12,12,'#fff');oval(198,198,10,10,'#81ffff')
}
if(i===8){
c.lineCap='round';c.lineJoin='round';
draw('M26 184 Q42 155 79 87 Q89 67 97 91 L118 152 L155 96 Q171 70 177 102 Q190 165 220 157',grad(25,175,215,95,'#ae86ff','#fff','#acdbff','#ff9eea'),22)
draw('M32 213 Q90 167 135 139 Q178 113 198 65 Q193 121 150 151 Q91 183 32 213',grad(33,212,182,89,'#a8a4ff00','#ffa4ed','#fff'))
star(195,68,35,'white')
}
if(i===9){
c.save();c.translate(128,128);c.rotate(-.43);
for(let j=0;j<2;j++){c.rotate(Math.PI);draw('M-108 17 C-104 -89 74 -99 76 -14 C77 23 25 46 3 35 C61 26 58 -26 8 -33 C-39 -40 -88 -18 -108 17',grad(-96,-63,67,21,...(j?['#c8dfff00','#80ddff','#fff']:['#f5c1ff00','#c994ff','#fff'])))}
c.restore();star(128,128,27,'white')
}
c.restore();el.className='icon';el.setAttribute('aria-hidden','true');return el
}
