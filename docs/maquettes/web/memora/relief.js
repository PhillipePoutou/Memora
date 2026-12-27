const memoraIcons=(()=>{
let serial=0
const icons=[
 [
  "Aujourd’hui",
  "#ff6948",
  "#ffe569",
  "sunrise",
  "<path fill=\"none\" stroke=\"#ffc258\" stroke-width=\"3.3\" stroke-linecap=\"round\" stroke-linejoin=\"round\" d=\"M23 3V6M9 10L11 12M36 10L34 12\"/><circle fill=\"U\" cx=\"23\" cy=\"23\" r=\"13.8\"/><path fill=\"H\" d=\"M2 28L19 22L29 26L39 21L46 27L27 40L3 34Z\" opacity=\"1\"/><path fill=\"#ea546e\" d=\"M19 22L29 26L35 31L24 36Z\" opacity=\"1\"/><path fill=\"F\" d=\"M2 28Q12 23 22 28L30 31L46 27L45 33L26 44L4 36Z\" opacity=\"1\"/><path fill=\"#6631a9\" d=\"M30 31L46 27L45 33L26 44Z\" opacity=\"0.48\"/>"
 ],
 [
  "Planning",
  "#e7355a",
  "#ff936d",
  "calendar-days",
  "<path fill=\"#8c719c\" d=\"M8 11L43 14L47 36L40 44L6 36Z\" opacity=\"1\"/><path fill=\"S\" d=\"M7 29L42 34L46 36L40 41L6 35Z\" opacity=\"1\"/><g transform=\"matrix(.91 .20 -.1 .89 3 -2)\"><g transform=\"rotate(0)\"><rect fill=\"#827998\" x=\"5\" y=\"9\" width=\"38\" height=\"35\" rx=\"3\"/><rect fill=\"P\" x=\"5\" y=\"6\" width=\"38\" height=\"35\" rx=\"3\"/><path fill=\"A\" d=\"M5 18V12Q5 6 11 6H37Q43 6 43 12V18Z\" opacity=\"1\"/><path stroke=\"#642841\" stroke-width=\"5\" stroke-linecap=\"round\" stroke-linejoin=\"round\" opacity=\"0.5\" d=\"M15 10V12M33 10V12\"/><path stroke=\"W\" stroke-width=\"3.4\" stroke-linecap=\"round\" stroke-linejoin=\"round\" opacity=\"1\" d=\"M15 4V11M33 4V11\"/><rect fill=\"#696589\" x=\"12\" y=\"22\" width=\"5\" height=\"4\" rx=\"1.3\"/><rect fill=\"#696589\" x=\"21\" y=\"22\" width=\"5\" height=\"4\" rx=\"1.3\"/><rect fill=\"#696589\" x=\"30\" y=\"22\" width=\"5\" height=\"4\" rx=\"1.3\"/><rect fill=\"#696589\" x=\"12\" y=\"31\" width=\"5\" height=\"4\" rx=\"1.3\"/><rect fill=\"#696589\" x=\"21\" y=\"31\" width=\"5\" height=\"4\" rx=\"1.3\"/><circle fill=\"A\" cx=\"33\" cy=\"33\" r=\"4\"/></g></g>"
 ],
 [
  "Emploi du temps",
  "#736e7f",
  "#fff8e9",
  "clock-3",
  "<g transform=\"matrix(.91 .15 0 .99 4 -3)\"><circle fill=\"#77607a\" cx=\"25\" cy=\"24\" r=\"21\"/><circle fill=\"S\" cx=\"27\" cy=\"23\" r=\"20\"/><circle fill=\"A\" cx=\"22\" cy=\"24\" r=\"20.8\"/><circle fill=\"#fdf4e6\" cx=\"23\" cy=\"23\" r=\"18\"/><path fill=\"#ffffff\" d=\"M6 22A17 17 0 0 1 36 12Q18 12 6 25Z\" opacity=\"0.63\"/><path stroke=\"#ad9b89\" stroke-width=\"2.2\" stroke-linecap=\"round\" stroke-linejoin=\"round\" opacity=\"1\" d=\"M23 8V10M23 36V38M8 23H10M36 23H38\"/><path stroke=\"#40354b\" stroke-width=\"3.5\" stroke-linecap=\"round\" stroke-linejoin=\"round\" opacity=\"1\" d=\"M14 17L23 23 30 12\"/><path stroke=\"#ed6040\" stroke-width=\"1.8\" stroke-linecap=\"round\" stroke-linejoin=\"round\" opacity=\"1\" d=\"M23 23L30 33\"/><circle fill=\"#f46039\" cx=\"23\" cy=\"23\" r=\"2.6\"/></g>"
 ],
 [
  "Agenda",
  "#da621f",
  "#ffce59",
  "notebook-tabs",
  "<path fill=\"#a9501d\" d=\"M6 9L14 3L44 11V39L36 45L6 35Z\" opacity=\"1\"/><path fill=\"P\" d=\"M36 16L43 11V37L36 42Z\" opacity=\"1\"/><path fill=\"#ffd97c\" d=\"M6 9L14 3L44 11L36 16Z\" opacity=\"1\"/><path fill=\"A\" d=\"M5 10Q5 7 9 8L36 15V45L7 36Q5 35 5 32Z\" opacity=\"1\"/><path fill=\"#b6461c\" d=\"M5 11Q5 7 10 8V37L6 35Z\" opacity=\"0.67\"/><path fill=\"none\" stroke=\"#fff6de\" stroke-width=\"3\" stroke-linecap=\"round\" stroke-linejoin=\"round\" d=\"M16 19L30 23M16 25L25 28\"/><path fill=\"#f43556\" d=\"M26 39L32 41V47L29 44L26 45Z\" opacity=\"1\"/>"
 ],
 [
  "Mes cours",
  "#4051ce",
  "#77caff",
  "book-open",
  "<g transform=\"matrix(1 .04 -.16 .97 4 0)\"><path fill=\"#253a93\" d=\"M2 16L45 14V40L24 46L2 40Z\" opacity=\"1\"/><path fill=\"A\" d=\"M2 12Q2 9 5 9L24 14L43 9Q46 9 46 12V37Q46 40 43 40Q31 39 24 44Q17 39 5 40Q2 40 2 37Z\" opacity=\"1\"/><path fill=\"P\" d=\"M5 8Q5 5 8 5Q17 5 24 11V40Q17 34 5 35Z\" opacity=\"1\"/><path fill=\"B\" d=\"M24 11Q30 6 40 5Q43 5 43 8V35Q31 34 24 40Z\" opacity=\"1\"/><path stroke=\"#aaa1be\" stroke-width=\"2\" stroke-linecap=\"round\" stroke-linejoin=\"round\" opacity=\"0.78\" d=\"M10 15L18 17M10 21L18 23\"/><path fill=\"#fa5062\" d=\"M31 7L38 5V23L34 20L31 23Z\" opacity=\"1\"/><path fill=\"#425dbe\" d=\"M24 11L27 9L24 40Z\" opacity=\"0.22\"/></g>"
 ],
 [
  "Évaluations",
  "#ad5938",
  "#ffba7d",
  "clipboard-check",
  "<g transform=\"matrix(.92 -.23 .1 .92 -1 8)\"><path fill=\"#94402a\" d=\"M9 8L43 10L45 43L41 47H11Z\" opacity=\"1\"/><g transform=\"rotate(0)\"><rect fill=\"A\" x=\"6\" y=\"6\" width=\"36\" height=\"39\" rx=\"3\"/><rect fill=\"P\" x=\"10\" y=\"10\" width=\"28\" height=\"30\" rx=\"2.6\"/><rect fill=\"#948da7\" x=\"15\" y=\"6\" width=\"18\" height=\"8\" rx=\"2.6\"/><rect fill=\"S\" x=\"15\" y=\"5\" width=\"18\" height=\"7\" rx=\"2.5\"/><circle fill=\"S\" cx=\"24\" cy=\"5.5\" r=\"4\"/><circle fill=\"#69677d\" cx=\"24\" cy=\"5.5\" r=\"1.7\"/><path stroke=\"#159c7a\" stroke-width=\"4.4\" stroke-linecap=\"round\" stroke-linejoin=\"round\" opacity=\"1\" d=\"M16 26L21 31 32 20\"/></g></g>"
 ],
 [
  "Flashcards",
  "#029f97",
  "#86f9d1",
  "zap",
  "<g transform=\"matrix(.93 .16 -.08 .9 3 -1)\"><path fill=\"#4335bb\" d=\"M2 11L30 2L38 32L12 42Z\" opacity=\"1\"/><g transform=\"rotate(-13 24 24)\"><rect fill=\"D\" x=\"6\" y=\"6\" width=\"28\" height=\"34\" rx=\"2.7\"/></g><g transform=\"rotate(11 24 24)\"><rect fill=\"#067676\" x=\"14\" y=\"8\" width=\"28\" height=\"35\" rx=\"2.7\"/><rect fill=\"A\" x=\"14\" y=\"6\" width=\"28\" height=\"35\" rx=\"2.7\"/><path fill=\"#fff9dc\" d=\"M30 11L19 25Q18 27 20 27H26L24 36L37 21H29Z\" opacity=\"1\"/></g></g>"
 ],
 [
  "Fiches mémo",
  "#e64d8f",
  "#ffb9d1",
  "sticky-note",
  "<g transform=\"matrix(.95 -.14 .16 .94 -3 5)\"><path fill=\"#933776\" d=\"M2 10H38L43 42L7 45Z\" opacity=\"1\"/><g transform=\"rotate(-10 24 24)\"><rect fill=\"#ab4687\" x=\"5\" y=\"7\" width=\"34\" height=\"34\" rx=\"4\"/></g><g transform=\"rotate(0)\"><path fill=\"A\" d=\"M8 10Q8 5 13 5H38Q43 5 43 10V28L30 41H12Q8 41 8 37Z\" opacity=\"1\"/><path fill=\"B\" d=\"M30 41V33Q30 28 35 28H43Z\" opacity=\"1\"/><path stroke=\"#9a2c65\" stroke-width=\"3\" stroke-linecap=\"round\" stroke-linejoin=\"round\" opacity=\"1\" d=\"M15 15H35M15 22H27\"/></g></g>"
 ],
 [
  "Statistiques",
  "#694be1",
  "#baa6ff",
  "chart-no-axes-column",
  "<rect x=\"4.55\" y=\"31\" width=\"6.9\" height=\"13\" rx=\"1.5\" fill=\"D\"/><rect x=\"15.150000000000002\" y=\"24.5\" width=\"6.9\" height=\"19.5\" rx=\"1.5\" fill=\"A\"/><rect x=\"25.85\" y=\"20\" width=\"6.9\" height=\"24\" rx=\"1.5\" fill=\"T\"/><rect x=\"36.55\" y=\"11\" width=\"6.9\" height=\"33\" rx=\"1.5\" fill=\"H\"/><path d=\"M8 25L18.6 18.5L29.3 14L40 5\" stroke=\"W\" stroke-width=\"2.6\" stroke-linejoin=\"round\"/><circle cx=\"8\" cy=\"25\" r=\"3.3\" fill=\"P\"/><circle cx=\"18.6\" cy=\"18.5\" r=\"3.3\" fill=\"P\"/><circle cx=\"29.3\" cy=\"14\" r=\"3.3\" fill=\"P\"/><circle cx=\"40\" cy=\"5\" r=\"3.3\" fill=\"P\"/>"
 ],
 [
  "J finis",
  "#0e986e",
  "#97efac",
  "folder-check",
  "<path fill=\"A\" d=\"M6 9L16 5L24 12L45 17L41 41L5 33Z\" opacity=\"1\"/><path fill=\"P\" d=\"M8 12L40 18V36L8 30Z\" opacity=\"1\"/><path fill=\"#0a7967\" d=\"M44 17L46 21L40 43L36 44Z\" opacity=\"1\"/><path fill=\"T\" d=\"M2 17Q2 14 6 15L41 23L37 44L6 36Z\" opacity=\"1\"/><path fill=\"#158e7e\" d=\"M2 17L41 23L36 26Z\" opacity=\"0.28\"/><path fill=\"none\" stroke=\"#fff\" stroke-width=\"3.6\" stroke-linecap=\"round\" stroke-linejoin=\"round\" d=\"M14 28L19 34L30 26\"/>"
 ],
 [
  "Écho",
  "#4d22d2",
  "#ad89ff",
  "bot",
  "<path fill=\"A\" d=\"M31 19Q43 14 40 4Q51 11 39 27Z\" opacity=\"1\"/><circle fill=\"A\" cx=\"11\" cy=\"12\" r=\"8\"/><circle fill=\"D\" cx=\"5\" cy=\"9\" r=\"3.8\"/><circle fill=\"#ddbfff\" opacity=\".27\" cx=\"13\" cy=\"13\" r=\"9.3\"/><path fill=\"E\" d=\"M6 23C6 13 14 7 23 7C34 6 42 13 42 23Q44 32 36 38Q30 44 21 42C10 42 4 34 6 23Z\" opacity=\"1\"/><circle fill=\"A\" cx=\"9\" cy=\"37\" r=\"5.6\"/><circle fill=\"D\" cx=\"40\" cy=\"32\" r=\"4.7\"/><circle stroke=\"#e1dcff\" fill-opacity=\".29\" fill=\"#d6edff\" cx=\"38\" cy=\"17\" r=\"7.3\"/><path fill=\"none\" stroke=\"W\" stroke-width=\"3.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" d=\"M17 20V24M29 20V24\"/><path fill=\"none\" stroke=\"W\" stroke-width=\"2.4\" stroke-linecap=\"round\" stroke-linejoin=\"round\" d=\"M19 30Q23 34 27 30\"/><circle fill=\"#ff91c9\" cx=\"14\" cy=\"28\" r=\"1.8\"/><circle fill=\"#ff91c9\" cx=\"32\" cy=\"28\" r=\"1.8\"/><circle fill=\"U\" cx=\"41\" cy=\"6\" r=\"2.7\"/>"
 ],
 [
  "Réglages",
  "#8997b8",
  "#dee6fc",
  "sliders-horizontal",
  "<g transform=\"matrix(.93 .15 -.13 .94 5 -2)\"><path stroke=\"A\" stroke-width=\"5\" stroke-linecap=\"round\" stroke-linejoin=\"round\" opacity=\"1\" d=\"M6 14H42M6 34H42\"/><circle fill=\"#596181\" cx=\"15\" cy=\"15\" r=\"7.5\"/><circle fill=\"D\" cx=\"15\" cy=\"13\" r=\"7\"/><circle fill=\"#596181\" cx=\"33\" cy=\"35\" r=\"7.5\"/><circle fill=\"S\" cx=\"33\" cy=\"33\" r=\"7\"/></g>"
 ]
]
function draw(i,style=0){
// Navigation, dessin sur une grille de 48 unités.
function reliefIcon(i,id){
 let defs='',count=0
 function paint(c){
   if(!c.includes(' '))return c
   const key=id+'g'+count++,stops=c.split(' ')
   defs+='<linearGradient id="'+key+'" x1="0" y1="0" x2=".35" y2="1">'+stops.map((s,k)=>'<stop offset="'+k/(stops.length-1)+'" stop-color="'+s+'"/>').join('')+'</linearGradient>'
   return 'url(#'+key+')'
 }
 const path=(c,d)=>'<path fill="'+paint(c)+'" d="'+d+'"/>',
 line=(c,w,d)=>'<path stroke="'+paint(c)+'" stroke-width="'+w+'" d="'+d+'"/>',
 box=(c,x,y,w,h,r)=>'<rect fill="'+paint(c)+'" x="'+x+'" y="'+y+'" width="'+w+'" height="'+h+'" rx="'+r+'"/>',
 dot=(c,x,y,r)=>'<circle fill="'+paint(c)+'" cx="'+x+'" cy="'+y+'" r="'+r+'"/>',
 turn=(deg,body)=>'<g transform="rotate('+deg+' 24 24)">'+body+'</g>',
 repeat=(n,fn)=>Array.from({length:n},(_,k)=>fn(k)).join(''),
 paper='#ffffff #f6f5ff #cdd7f1',steel='#fcffff #ccdaed #7786a7'
 let art
 const ink='#19172e',white='#ffffff',violet='#d8beff #a279ff #6534eb'
 switch(i){
 case 0:
  art=line('#ffcc68',4,'M24 5V9M7 13L10 16M41 13L38 16')+
  path('#fff39b #ffbd38 #ff7838','M8 30a16 16 0 0 1 32 0Z')+
  box('#ffb055 #ff7053',2,28,44,5,2.5)+box('#ff9875 #ff586f',11,37,26,4,2)
  break
 case 1:
  art=box('#ffb09f #ff627a #e9365c',5,8,38,35,8)+
  line('#ffe6db',4.5,'M15 5V12M33 5V12')+
  path('#fff9fc #ffe1ec','M5 18H43V35Q43 43 35 43H13Q5 43 5 35Z')+
  repeat(6,k=>dot(k===4?'#fc4366':'#b46280',15+9*(k%3),26+8*Math.floor(k/3),k===4?3.5:2.4))
  break
 case 2:
  art=dot('#ffffff #ede9e2 #bdb8c1',24,24,20)+
  path('#ffd79c #ff9949','M24 24V7A17 17 0 0 1 39 32Z')+line(ink,4,'M24 12V24L33 29')
  break
 case 3:
  art=box('#88efcf #23cfab #099e8b',8,5,33,38,7)+
  line('#a2ffe4',4,'M5 15H12M5 24H12M5 33H12')+
  line(white,4,'M20 17H33M20 25H30M20 33H26')
  break
 case 4:
  art=path('#79cdff #4683ff #4051dd','M3 13Q12 11 24 17Q35 11 45 13V40Q34 38 24 43Q14 38 3 40Z')+
  path('#edfaff #a3d8ff','M6 6Q15 6 22 12V37Q15 32 6 32Z')+
  path('#ffffff #cde5ff','M42 6Q33 6 26 12V37Q33 32 42 32Z')
  break
 case 5:
  art=path('#fd6962 #c72b5c','M14 24L7 43L16 40L20 46L26 30L30 46L35 40L43 43L34 24Z')+
  dot('#fff29b #ffca45 #fb8626',24,20,17)+line('#9c4220',4,'M16 20L22 26L33 14')
  break
 case 6:
  art=turn(-17,box('#b0afff #5763ee #3a32ab',6,7,27,32,5))+
  turn(13,box(violet,15,7,27,34,5)+path(white,'M31 11L19 26H27L25 37L38 21H30Z'))
  break
 case 7:
  art=path('#ffc4ec #ff88cc #e6479b','M6 12Q6 5 13 5H35Q42 5 42 12V28L27 43H13Q6 43 6 36Z')+
  path('#ffecfb #ffcaee','M27 43V34Q27 28 33 28H42Z')+line('#9a2c6c',3.6,'M15 15H33M15 23H25')
  break
 case 8:
  art=box('#a6f1ff #439df4',5,31,9,12,2)+box(violet,19,24,9,19,2)+box('#ffc2ee #f15b9f',33,16,9,27,2)+
  line('#ebe6ff',3.3,'M8 23L23 15L38 6')+dot(white,8,23,3.4)+dot(white,23,15,3.4)+dot(white,38,6,3.4)
  break
 case 9:
  art=path('#97edb3 #2aa673','M4 35V12Q4 7 9 7H18L24 13H39Q44 13 44 18V35Z')+
  path('#a3f19e #44d588 #13a876','M4 19H44V35Q44 41 38 41H10Q4 41 4 35Z')+
  line('#114639',4,'M16 29L22 34L32 24')
  break
 case 11:
  art=line('#bcbcd7',5,'M6 14H42M6 34H42')+dot(ink,17,14,10)+dot(steel,17,14,7.5)+dot(ink,32,34,10)+dot(violet,32,34,7.5)
 }
 return '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 48 48" fill="none" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><defs>'+defs+'</defs>'+art+'</svg>'
}
 let [name,a,b,s,body]=icons[i],id='m'+serial++
 if(style===0&&i!==10)return reliefIcon(i,id)
 const grad=(key,x,y)=>'<linearGradient id="'+id+key+'" x1="0" x2=".6" y1="0" y2="1"><stop stop-color="'+x+'"/><stop offset="1" stop-color="'+y+'"/></linearGradient>'
 let defs=grad('A',b,a)+grad('B', '#faf7ff',b)+grad('C','#f892ff',a)
 const extra={U:['#fff388','#ff7827'],H:['#ffb588','#ea5374'],F:['#ff8b6a','#9944b5'],P:['#ffffff','#d8daea'],S:['#fffef9','#a8aec5'],D:['#80cfff','#3660dc'],T:['#99f2cd','#159b98'],E:['#95cfff','#5621d6']}
 for(const [key,pair] of Object.entries(extra))if(body.includes('"'+key+'"')){
  if(style===0)defs+=key==='E'?'<radialGradient id="'+id+'E" cx=".29" cy=".19" r=".89"><stop stop-color="#98eaff"/><stop offset=".43" stop-color="#7758ff"/><stop offset=".8" stop-color="#5121d4"/><stop offset="1" stop-color="#30117d"/></radialGradient>':grad(key,...pair)
  body=body.replaceAll('"'+key+'"','"'+(style===0?'url(#'+id+key+')':pair[1])+'"')
 }
 if(style===2){
  const paths=[
   ['M5 30H43M11 30A13 13 0 0 1 37 30M24 5V9M6 14L9 17M42 14L39 17','M12 37H36M19 43H29'],
   ['M11 10H37Q42 10 42 15V37Q42 42 37 42H11Q6 42 6 37V15Q6 10 11 10ZM6 20H42','M15 5V13M33 5V13M15 28H16M24 28H25M33 28H34M15 35H16M24 35H25'],
   ['M24 5A19 19 0 1 1 23.99 5','M24 13V24L32 29'],
   ['M13 6H35Q40 6 40 11V37Q40 42 35 42H13Q8 42 8 37V11Q8 6 13 6Z','M5 15H12M5 24H12M5 33H12M21 16H31M21 24H28'],
   ['M5 9Q14 6 24 12Q34 6 43 9V37Q33 35 24 41Q15 35 5 37ZM24 12V41','M33 10V23L36 20L39 22V10'],
   ['M16 9H12Q7 9 7 14V37Q7 42 12 42H36Q41 42 41 37V14Q41 9 36 9H32M16 5H32V14H16Z','M16 27L22 33L33 22'],
   ['M9 33L5 12Q4 8 8 7L25 4M19 10L40 14Q44 15 43 19L39 40Q38 44 34 43L13 39Q10 38 11 34L15 13Q16 9 19 10Z','M30 19L22 27H30L24 34'],
   ['M8 12Q8 6 14 6H36Q42 6 42 12V29L29 42H14Q8 42 8 36ZM29 41V33Q29 29 33 29H41','M17 16H33M17 23H25'],
   ['M8 42V32M19 42V25M29 42V21M40 42V12','M8 25L19 18L29 14L40 5'],
   ['M5 14Q5 9 10 9H19L24 15H38Q43 15 43 20V35Q43 40 38 40H10Q5 40 5 35Z','M17 27L23 33L32 23'],
   ['M8 24C8 3 42 1 42 24S8 48 8 24ZM5 8L10 11','M19 21V24M30 21V24M21 31Q24 34 28 31'],
   ['M5 14H10M22 14H43M5 34H26M38 34H43','M16 8A6 6 0 1 1 15.99 8M32 28A6 6 0 1 1 31.99 28']
  ]
  body='<g stroke-width="4"><path stroke="A" d="'+paths[i][0]+'"/><path stroke="B" d="'+paths[i][1]+'"/></g>'
 }
 const colors=style===0?['url(#'+id+'A)','url(#'+id+'B)','url(#'+id+'C)','#fff']:style===1?[a,b,'#f596ee','#fff']:[b,a,b,'#fff']
 body=body.replace(/"([ABCW])"/g,(_,k)=>'"'+colors['ABCW'.indexOf(k)]+'"')
 return '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 48 48" fill="none" stroke-linecap="'+(style===2?'round':'butt')+'" stroke-linejoin="'+(style===2?'round':'miter')+'" aria-hidden="true"><defs>'+(style===0?defs:'')+'</defs>'+body+'</svg>'
}
return {icons,draw}
})()
