const subjects=[
 ['Mathématiques','Règle et équerre','#4ca8ff','#b3f6ff','#2561dc'],
 ['Français','Parchemin et stylo plume','#ff6468','#ffbeb0','#be2354'],
 ['Anglais','Cabine londonienne','#a984ff','#e1caff','#5441bd'],
 ['Physique-chimie','Erlenmeyer','#39beff','#c0ffff','#4356ef'],
 ['SVT','Microscope et feuille','#25c6ae','#94ffe5','#08778c'],
 ['Histoire-géographie','Sablier et carte ancienne','#9faec7','#eaf4ff','#526184'],
 ['Espagnol','Éventail','#596eee','#9fd8ff','#3230af'],
 ['Musique','Clavier de piano','#78cd60','#ddff8e','#188276'],
 ['Technologie','Ordinateur et code','#cd8a62','#ffddb1','#8c4a49'],
 ['Arts plastiques','Palette et pinceau','#ff75c7','#ffcfed','#bd3995'],
 ['EMC','Balance de la justice','#ffaf3e','#fff4a8','#d05a27'],
 ['Grec','Oméga','#ffdb24','#fff5a2','#f5ba10']
]
let artId=0
function drawing(i){
 const [name,label,c,lo,hi]=subjects[i],id='sub'+(++artId)+'_'
 let defs=''
 function gradient(key,stops,x,y){
  defs+='<linearGradient id="'+id+key+'" x1="0" x2="'+x+'" y1="0" y2="'+y+'">'+stops.map(([offset,tone,alpha])=>'<stop offset="'+offset+'" stop-color="'+tone+'" stop-opacity="'+alpha+'"/>').join('')+'</linearGradient>'
  return 'url(#'+id+key+')'
 }
 function grad(key,colors,x=0,y=1){
  const [light,mid,dark=mid]=colors
  const tone=key==='b'?lo:light
  const alpha=i===11?.9:key==='n'?.78:key==='d'?.59:.65
  gradient(key+'rim',[[0,tone,.83],[.33,tone,.28],[.62,mid,.08],[1,dark,.46]],.28,1)
  gradient(key+'side',[[0,mid,.33],[.4,dark,.8],[.8,mid,.56],[1,dark,.66]],1,.18)
  return gradient(key,[[0,tone,alpha+.13],[.35,mid,alpha],[.57,mid,alpha-.21],[.9,dark,alpha+.09],[1,mid,.58]],x,y)
 }
 const A=grad('a',[lo,c,hi],.45),B=grad('b',['#fff',lo,c],.75),D=grad('d',[c,hi,'#211943'],.9),G=grad('g',['#fffbc8','#ffcd57','#f18732'],.5),P=grad('p',['#fffdf2','#ffe8ae','#f3ac63'],.65),W=grad('w',['#fff','#e5edff','#a2b3de'],.38),N=grad('n',['#484575','#151638'],.45),R=grad('r',['#ffad94','#ff405a','#bf103c'],.5),T=grad('t',['#e4ffbc','#44e796','#078d72'],.8)
 const pane=(tag,attrs,f,large=true)=>{
  const shape='<'+tag+' '+attrs
  if(f==='none')return shape+' fill="none"/>'
  if(!f.startsWith('url('))return shape+' fill="'+f+'" fill-opacity="'+(large?.53:.82)+'"/>'
  const key=f.slice(id.length+5,-1)
  const edge=({g:'#ffce77',p:'#f6c68b',w:'#c4d2ec',n:'#8f90bc',r:'#ff7b82',t:'#56dfaa',d:c})[key]||lo
  if(!large)return shape+' fill="'+edge+'" fill-opacity=".72"/>'
  const face=shape+' fill="'+f+'"'
  const slab=shape+' fill="none" stroke="url(#'+id+key+'side)" stroke-width="1.65" transform="translate(.4 1.1)"/>'
  const rim=shape+' fill="none" stroke="url(#'+id+key+'rim)" stroke-width="1.22"/>'
  return slab+face+'/>'+rim
 }
 const p=(d,f,attr='')=>pane('path','d="'+d+'" '+attr,f),
 l=(d,f,w=2)=>p(d,'none','stroke="'+f+'" stroke-opacity=".69" stroke-width="'+w+'"'),
 o=(x,y,r,f)=>pane('circle','cx="'+x+'" cy="'+y+'" r="'+r+'"',f,r>=5),
 b=(x,y,w,h,r,f)=>pane('rect','x="'+x+'" y="'+y+'" width="'+w+'" height="'+h+'" rx="'+r+'"',f,h>=6&&w>=6),
 g=(s,t='',cl='')=>'<g transform="'+t+'" class="'+cl+'">'+s+'</g>',
 rep=(n,F)=>Array.from({length:n},(_,k)=>F(k)).join('')
 let main='',detail=''
 if(i===0){
 main=g(p('M16 20Q16 13 21 18L91 81Q95 86 87 86H21Q16 86 16 81ZM31 48V72H58Z',A,'fill-rule="evenodd"')+rep(9,k=>l('M'+(26+k*6)+' 85v-'+(k%2?4:7),lo,1.4)),'rotate(-5 50 50)')
 detail=g(b(5,38,92,21,4,B)+rep(14,k=>l('M'+(11+5*k)+' 56v-'+(k%3?5:10),'#96d9ff',1.8))+o(87,48,4,hi)+o(87,49,2,lo),'rotate(-47 50 50)')
 }else if(i===1){
 const paper=gradient('page',[[0,'#e1c0a3',1],[.18,'#f1dbc1',1],[.78,'#efdbc6',1],[1,'#cfab8f',1]],1,.1)
 const curl=gradient('curl',[[0,'#c59f82',1],[.29,'#ebd3b6',1],[1,'#d7b395',1]],0,1)
 main=g('<g class="matte"><rect x="14" y="12" width="59" height="15" rx="7" fill="#ab795f"/><path d="M18 18Q18 12 25 12H76C62 20 80 75 62 85H10C24 63 9 44 18 18" fill="'+paper+'"/><path d="M16 70H59Q68 71 67 81L15 79Z" fill="#af795e" opacity=".32"/><rect x="8" y="71" width="55" height="16" rx="8" fill="'+curl+'"/><circle cx="59" cy="79" r="8" fill="#ae795a"/><circle cx="59" cy="79" r="5.6" fill="#ebcfaf"/><path d="M56 80Q56 74 61 77Q64 80 60 81" stroke="#b48164" stroke-width="1.5"/>'+l('M29 30H54M29 40H48M29 50H42','#966c58',2.6)+l('M26 62Q37 52 33 60T48 58',hi,2)+'</g>','rotate(-6 44 50)')
 detail=g(p('M62 78L54 61L58 53H67L71 61Z',G)+l('M62 76V62','#71314a',1.9)+o(62,61,2.4,N)+b(54,4,17,51,7,D)+b(54,6,14,47,6,R)+b(53,45,19,8,2,G)+l('M68 13V32',G,3),'rotate(32 62 50)')
 }else if(i===2){
 main=b(21,19,46,71,4,R)+p('M66 21L80 25V84L66 90Z',D)+rep(4,j=>rep(3,k=>b(29+k*10.4,36+j*11.7,8.5,9.5,1,j===0?lo:N)))+rep(4,j=>p('M69 '+(36+j*11.7)+'l8 1v9l-8 1Z',N))+b(26,22,36,9,2,'#ffe7ce')+rep(8,k=>b(29+k*4,24,2.5,4,1,'#ae2447'))+b(20,86,48,6,2,'#551b48')+b(23,53,4,10,2,G)
 detail=p('M19 21Q25 6 46 6Q69 6 82 24L66 21Z',R)+b(18,18,51,5,2,R)+p('M33 53L54 36H58L34 57Z','#ffffff42')
 }else if(i===3){
 main=p('M36 16H64V40L90 78Q96 91 80 91H20Q5 90 10 78L36 40Z',grad('glass',['#f6ffff','#a4eaff','#6089fc'],.75))+p('M28 58Q38 51 51 57T73 59L85 78Q90 87 77 87H21Q10 87 15 78Z',A)+p('M28 58Q39 50 51 57T73 59Q57 69 44 61Q35 57 28 58',lo)+b(30,11,40,12,6,B)+l('M62 68H73M67 76H79','#c1d9e7',2)
 detail=g(o(50,47,4,lo)+o(55,70,6,B)+o(40,78,3,'white')+o(65,35,3,c)+o(73,24,4,B),'','bubble')
 }else if(i===4){
 main=l('M44 83H56C94 82 93 29 60 29',D,15)+l('M50 79C86 84 89 33 61 33',B,8)+b(13,79,73,11,5,A)+b(18,61,40,7,3,N)+b(24,68,12,11,2,D)+g(b(33,8,16,43,4,D)+b(29,17,24,29,4,W)+b(30,17,22,10,2,A)+b(30,5,22,8,3,N)+b(35,47,12,9,2,N),'rotate(36 41 30)')+o(55,37,11,hi)+o(55,36,8,B)+o(55,36,4,hi)
 detail=p('M62 28Q55 6 88 7Q90 35 62 28',T)+l('M58 34L80 14','#05726b',2)+p('M62 28Q70 14 88 7Q90 35 62 28','#caff9d55')
 }else if(i===5){
 main=g(p('M8 31L31 23L52 31L75 24V79L52 86L31 78L8 86Z',P)+p('M31 23L52 31V86L31 78Z','#af624438')+l('M15 42Q28 40 20 56T38 67T52 52','#a36546',2.5).replace('stroke-width','stroke-dasharray="3 5" stroke-width')+l('M12 67L22 77M22 67L12 77','#e64b46',3)+o(37,43,8,'#dc9c56')+p('M37 32L40 44L37 54L34 42Z','#954831'),'rotate(-9 40 55)')
 detail=g(l('M46 21V80M86 21V80',hi,5)+p('M51 23H81Q81 39 69 47V51Q81 60 81 77H51Q51 60 63 51V47Q51 39 51 23',B)+p('M55 32H77L66 48ZM53 75L66 64L79 75Z',G)+l('M66 45V67','#ffb749',1.8)+b(40,13,51,11,5,A)+b(40,76,51,11,5,A),'rotate(8 65 50)')
 }
 else if(i===6){
 main=rep(11,k=>g(p('M50 80L40 16Q50 10 60 16Z',k%2?A:D)+p('M42 25Q50 21 58 25L57 29Q50 25 43 29Z',G)+p('M50 79L48 42H52Z',G)+o(50,34,2,'#ffdea0'),'rotate('+(k-5)*12+' 50 80)'))
 detail=l('M12 58L50 80L88 58',G,6)+o(50,80,7,G)+o(50,80,3,hi)+l('M51 85Q53 91 61 89',G,2)+p('M58 88L65 86L72 94L61 96Z',R)
 }else if(i===7){
 main=g(b(6,18,88,58,8,A)+rep(7,k=>b(12+k*11,34,10,38,2,W))+[0,1,3,4,5].map(k=>b(19+k*11,33,7,24,1.8,N)).join('')+o(15,26,2.4,'white')+o(22,26,2.4,G)+b(59,24,23,4,2,hi)+b(70,22,6,8,2,'white'),'rotate(-9 50 50)')
 detail=g(p('M69 27V10L88 5V24H84V12L73 15V27Z',B)+o(68,27,5,B)+o(83,24,5,B),'','bubble')
 }else if(i===8){
 main=b(11,12,78,59,7,A)+b(15,16,70,51,4,N)+p('M15 20Q15 16 19 16H57L22 67H15Z','#ffffff0e')+o(50,18.5,1.3,lo)+p('M11 68H89L97 80Q98 87 90 87H10Q2 87 3 80Z',hi)+p('M11 68H89L97 80Q98 83 92 83H8Q2 83 3 80Z',B)+p('M17 70H83L86 75H14Z',D)+b(40,77,20,4,2,'#ffffffaa')
 detail=l('M36 32L25 42L36 51M64 32L75 42L64 51',lo,5)+l('M55 27L45 56','#97c5c1',5)
 }else if(i===9){
 const shape='M49 10C-4 8 -8 87 39 88C66 89 47 64 66 64C107 64 91 10 49 10ZM25 64A6 6 0 1 1 37 64A6 6 0 1 1 25 64'
 main=p(shape,B,'fill-rule="evenodd"')+[[22,43,R],[37,27,G],[57,26,T],[73,41,A]].map(([x,y,f])=>o(x,y+2,8,'#71146844')+o(x,y,8,f)).join('')
 detail=g(p('M59 66L61 9Q65 -2 69 9L71 66Z',D)+b(59,55,12,15,2,G)+p('M59 69Q51 76 63 92Q64 86 71 81Q76 74 71 69Z',N)+p('M58 77Q66 81 72 76Q72 81 63 92Z',A),'rotate(37 65 54)')
 }else if(i===10){
 main=b(45,17,10,64,5,G)+b(30,75,40,9,4,A)+b(21,82,58,8,4,G)
 detail=g(l('M6 57L21 23L36 57M64 57L79 23L94 57',lo,2.8)+b(12,19,76,8,4,G)+[21,79].map(x=>o(x,23,5,G)+p('M'+(x-18)+' 56h36a18 15 0 0 1-36 0',A)+b(x-18,54,36,5,2.5,G)).join('')+o(50,23,9,D)+o(50,22,6,G)+o(50,10,5,G),'rotate(-5 50 25)')
 }else{
 const omega='M11 76H25C-7 32 19 8 50 8S107 32 75 76H89V89H56V75C83 51 77 21 50 21S17 51 44 75V89H11Z'
 main=p(omega,A)
 }
 return '<svg class="sketch subjectArt" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100" stroke-linecap="round" stroke-linejoin="round" stroke="none" fill="none" aria-hidden="true"><defs>'+defs+'</defs><g stroke="none" fill="none" opacity="1"><g class="bodyGlass">'+main+'</g><g class="accent">'+detail+'</g></g></svg>'
}
