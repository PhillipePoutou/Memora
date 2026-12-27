const $=id=>document.getElementById(id),icon=s=>'<i data-lucide="'+s+'"></i>',titles=['Aujourd’hui','Planning','Emploi du temps','Mes cours','Évaluations','Flashcards','Fiches mémo','Statistiques','J finis','Réglages','Écho'],symbols=['house','calendar-days','clock','book-open','clipboard-check','layers','notebook-pen','chart-column','folder-check','settings','message-circle'],colors=['#aa74ff','#fa7594','#74cbff','#9094ff','#feb954','#57efcf','#ff86cd','#9282ff','#84cd63','#bcc7ef','#ce8ffc']
let page=3,mode=0,fx=matchMedia('(prefers-reduced-motion: reduce)').matches?4:2,paused=fx===4,stage=3,done=2,celebrate=-10,clock=0,hidden=false
const courses=[['Mathématiques','Calcul littéral','sigma','#486de1',7,12],['Français','Les subordonnées','feather','#c64573',3,8],['Anglais','La voix passive','messages-square','#8a50da',15,9],['Physique-chimie','Gravitation universelle','atom','#088ec4',1,6],['SVT','Le système nerveux','dna','#0b9e91',30,11],['Histoire-géo','La Seconde Guerre mondiale','landmark','#657596',60,10]]
$('logo').append(art())
function fold(){let b=document.body.classList.toggle('mini');$('fold').ariaLabel=b?'Déployer le menu':'Réduire le menu'}
function toon(i){
 const slot=memoraIcons.icons.findIndex(([title])=>title===titles[i])
 return memoraIcons.draw(slot).replace('<svg ','<svg class="toon" ')
}
function styleNav(k){mode=k;document.querySelector('nav').innerHTML=[0,1,2,3,4,5,6,7,8,9].map(i=>([3,9].includes(i)?'<hr>':'')+'<button style="--t:'+colors[i]+'" title="'+titles[i]+'" aria-label="'+titles[i]+'" onclick="go('+i+')" class="'+(page===i?'active':'')+'">'+(mode?'<div class="crystal">'+icon(symbols[i])+'</div>':toon(i))+'<span>'+titles[i]+'</span></button>').join('');[...($("styles")?.children||[])].forEach((b,j)=>b.classList.toggle('active',k===j));if(typeof schoolMenu==='function')schoolMenu();lucide.createIcons()}
function effect(k){fx=k;paused=k===4;$('effects').innerHTML=['Fondu','Glissé','Relief','Sur mesure','Sans'].map((n,i)=>'<button class="'+(i===k?'active':'')+'" onclick="effect('+i+')">'+n+'</button>').join('');go(page)}
function animate(){let el=$('view'),cards=[...el.querySelectorAll('.panel,.tile,.row')];if(fx===4)return;let play=(e,t,d=0,time=460)=>e.animate([{opacity:0,transform:t},{opacity:1,transform:'none'}],{duration:time,delay:d,easing:'cubic-bezier(.18,.72,.23,1)',fill:'backwards'});el.getAnimations().forEach(a=>a.cancel());if(fx<2)return play(el,fx?'translateX(85px)':'none');cards.forEach((e,i)=>play(e,fx===2?'translateY(35px) scale(.91)':page===5?'perspective(800px) rotateY(-80deg)':page===3?'perspective(680px) rotateX(-55deg) translateY(-20px)':page===0?'scale(.4) rotate(25deg)':page===7?'scaleY(.08)':'translateX('+(i%2?95:-95)+'px)',i*63,570))}
function badge(i){return '<span class="subjectBadge" aria-hidden="true">'+drawing(i)+'</span>'}
function tile([m,t,s,col,j,n],i){return '<button class="tile" onclick="openCourse('+i+')" style="--tone:'+col+'"><div class="cover"><b>J'+j+'</b>'+badge(i)+'</div><small>'+m+' · '+n+' chapitres</small><h2>'+t+'</h2><div class="track"><div style="width:'+([52,34,65,21,76,88][i])+'%"></div></div></button>'}
function row(i,r){let [m,t,s]=courses[i];return '<button class="row" onclick="openCourse('+i+')">'+badge(i)+'<small>'+m+'</small>'+t+'<b>'+r+'</b></button>'}
function openCourse(i){let [m,t,s,col,j]=courses[i];$('detail').innerHTML='<small>'+badge(i)+m+' · J'+j+'</small><h2>'+t+'</h2><p>Que veux-tu revoir ?</p>'+[5,6,1].map(k=>'<button class="choice" onclick="$(\'detail\').close();go('+k+')">'+titles[k]+'</button>').join('')+'<button class="choice" onclick="$(\'detail\').close()">Fermer</button>';$('detail').showModal()}
function hideEcho(v){hidden=v;$('assistant').hidden=v;if(page===9)go(page)}
const switchEcho=()=>'<button class="choice" onclick="hideEcho(!hidden)">'+(hidden?'Afficher':'Masquer')+' Écho à l’écran</button>'
function go(i){
if($('echoMenu')?.matches(':popover-open'))$('echoMenu').hidePopover()

if(typeof today==="function"&&i===0)return today();
if(typeof school==='function'&&[1,2,11].includes(i))return school(i);
if(typeof library==='function'&&i===3)return library();
page=i;styleNav(mode);$('crumb').textContent='Memora　/　'+titles[i];$('hint').textContent=i===1?'Mardi dépasse ton plafond de 4 J.':i===5?'Essaie de répondre avant de retourner la carte.':''
let info=['4 J à réviser','Semaine du 21 au 27 décembre','Lundi 21 décembre','6 matières · 56 chapitres','Contrôles à venir','Anglais · Carte 1 sur 8','Tes dernières fiches','Données de démonstration · Décembre 2026','Chapitres maîtrisés','Personnalisation','Assistant de révision'][i]
let content=''
if(i===3)content='<a class="primary" href="cours.html">Essayer les classeurs 3D →</a><div class="grid">'+courses.map(tile).join('')+'</div>'
else if(i===0)content='<div class="panel space"><button class="planet" onclick="openCourse(0)">Commencer</button></div>'+[0,1,2,3].map(k=>row(k,'J'+courses[k][4])).join('')
else if(i===5)content='<button class="panel flash" onclick="this.classList.toggle(\'back\');this.querySelector(\'h2\').textContent=this.classList.contains(\'back\')?\'The letter was written by Tom.\':\'Tom wrote the letter.\';if(fx!==4)this.animate([{transform:\'rotateY(82deg)\'},{transform:\'none\'}],350)"><small>'+badge(2)+'Transforme à la voix passive</small><h2>Tom wrote the letter.</h2>Retourner la carte</button>'
else if(i===9)content='<div class="panel"><h2>Écho</h2><p>Retrouve Écho en bas à droite de l’écran.</p><a class="choice" href="identite.html">Logo et mascotte</a>'+switchEcho()+'</div>'
else if(i===7)content=marksChart()+'<h2>Mémorisation par matière</h2>'+courses.slice(0,6).map(([m,t,s,col],k)=>'<div class="panel" style="--tone:'+col+'">'+badge(k)+m+' · '+[82,74,89,61,91,85][k]+' %<div class="track"><div style="width:'+ [82,74,89,61,91,85][k]+'%"></div></div></div>').join('')
else if(i===8)content='<div class="panel"><h2>Aucun J100 terminé</h2><p>Tes chapitres terminés apparaîtront ici.</p><button class="primary" onclick="go(3)">Mes cours</button></div>'
else content=({1:['Lun. · 3 J','Mar. · 5 J','Mer. · 2 J','Jeu. · 1 J','Ven. · 2 J'],2:['8 h','9 h','10 h','11 h'],4:['8 janv.','12 janv.','15 janv.'],6:['Fiche 1','Fiche 2','Fiche 3','Fiche 4']}[i]).map((v,k)=>row(k,v)).join('')
$('view').innerHTML='<h1>'+titles[i]+'</h1><p>'+info+'</p>'+content;lucide.createIcons();animate();window.scrollTo(0,0)}
if(typeof library==='function'){schoolInit();fx=paused?4:3;if(typeof today==="function"&&!location.pathname.endsWith("cours.html"))today();else library()}else effect(fx)

function marksChart(span=3){
 const labels=span===1?['1 déc.','5 déc.','9 déc.','13 déc.','17 déc.','21 déc.']:span===3?['1 oct.','17 oct.','2 nov.','18 nov.','4 déc.','21 déc.']:['Janv.','Févr.','Mars','Avr.','Mai','Juin','Juil.','Août','Sept.','Oct.','Nov.','Déc.']
 const data=span===1?[15.1,15.4,15.3,15.8,16,16.2]:span===3?[14.4,15,14.7,15.5,15.3,16.2]:[13.8,14.5,14.1,15,14.8,15.6,null,null,14,15,15.5,16.2]
 const x=i=>36+i*530/(data.length-1),y=v=>10+(18-v)*25
 let path='',dots=''
 data.forEach((v,i)=>{
   if(v==null)return
   path+=(data[i-1]==null?'M':'L')+x(i)+' '+y(v)
   dots+='<circle tabindex="0" role="img" aria-label="'+labels[i]+' · '+v.toFixed(1).replace('.',',')+' sur 20" onfocus="readMark(this)" onpointerenter="readMark(this)" onclick="readMark(this)" cx="'+x(i)+'" cy="'+y(v)+'" r="5"/>'
 })
 return '<section class="marksCard"><div class="marksHead"><strong>Moyenne générale</strong><div>'+[1,3,12].map(n=>'<button aria-pressed="'+(span===n)+'" onclick="this.closest(\'.marksCard\').outerHTML=marksChart('+n+');document.querySelector(\'.marksHead [aria-pressed=true]\').focus()">'+(n===12?'Année':n+' mois')+'</button>').join('')+'</div></div><output>'+labels.at(-1)+' · 16,2 / 20</output><div class="marksPlot"><svg viewBox="0 0 600 200" aria-label="Évolution des notes sur 20">'+[12,14,16,18].map(v=>'<text x="4" y="'+(y(v)+5)+'">'+v+'</text><path d="M30 '+y(v)+'H580" stroke="#ffffff20"/>').join('')+'<path d="'+path+'" stroke="#b09aff" stroke-width="3" stroke-linejoin="round" fill="none"/>'+dots+labels.map((l,i)=>'<text x="'+x(i)+'" y="188" text-anchor="middle">'+l+'</text>').join('')+'</svg></div></section>'
}
function readMark(point){
 point.closest('.marksCard').querySelector('output').textContent=point.getAttribute('aria-label').replace(' sur ',' / ')
}
