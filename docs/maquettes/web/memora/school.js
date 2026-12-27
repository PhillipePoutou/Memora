const extra=[['Espagnol','Présent','languages','#3955bc'],['Musique','Le rythme','headphones','#65a02d'],['Technologie','Programmation','code','#ad6c42'],['Arts plastiques','Perspective','palette','#cd569a'],['EMC','La citoyenneté','scale','#d59122'],['Grec','Les déclinaisons','omega','#967127']]
let year='2026',term=0,weekday=-1
function schoolInit(){
courses.push(...extra)
lessons.push(['Saludos','La familia','El presente','La ciudad'],['Les nuances','Le tempo','Le rythme','La polyphonie'],['Les réseaux','Les capteurs','Programmation','Robotique'],['Le portrait','Le contraste','La perspective','Le collage'],['La citoyenneté','La République','La justice','Les institutions'],['Les déclinaisons','La famille','L’agora','La mythologie'])
titles.push('Agenda');symbols.push('list-checks');colors.push('#a98dfd')
}
const previous=['Fractions|Nombres relatifs|Puissances|Triangles','La nouvelle|Le théâtre|Les temps du récit|La poésie','Daily life|School|Travel|London','Les circuits|La lumière|Les mouvements|Les molécules','Digestion|Respiration|Reproduction|Géologie','Les Lumières|La Révolution|Les villes|Les migrations','La casa|Los colores|La escuela|La hora','La voix|Le jazz|Les instruments|Le timbre','Les objets|Les matériaux|Internet|Les algorithmes','Les ombres|La couleur|Le volume|La composition','Les libertés|Les droits|La solidarité|Les règles','Athènes|Les dieux|La ville|La maison']
const yearPick=()=>'<select aria-label="Année scolaire" onchange="year=this.value;library()">'+['2026','2025'].map(y=>'<option '+(year===y?'selected':'')+' value="'+y+'">'+y+' – '+(+y+1)+'</option>').join('')+'</select>'
function schoolMenu(){
let nav=document.querySelector('nav'),btn=document.createElement('button');btn.innerHTML=toon(11)+'<span>Agenda</span>';btn.title='Agenda';btn.ariaLabel='Agenda';btn.onclick=()=>go(11);btn.className=page===11?'active':'';nav.children[2].after(btn)}
function school(i){page=i;styleNav(0);$('hint').textContent='';$('crumb').textContent='Memora　/　'+titles[i];if(i===11)agenda();else calendar(i);window.scrollTo(0,0)}
let work=[],events={},filterBy='all',query='',filterCourse='all'
try{work=JSON.parse(localStorage.memoraWork);events=JSON.parse(localStorage.memoraEvents||'{}')}catch{work=[{id:1,m:0,t:'Développer et réduire les expressions de l’exercice 12 p. 68.',d:'2026-12-21'},{id:2,m:1,t:'Repérer les propositions subordonnées dans le texte.',d:'2026-12-21'},{id:3,m:2,t:'Réviser la voix passive et écrire cinq phrases.',d:'2026-12-22'}]}
const dateName=d=>new Date(d+'T12:00:00').toLocaleDateString('fr-FR',{weekday:'long',day:'numeric',month:'long'}),safe=s=>s.replaceAll('&','&amp;').replaceAll('<','&lt;').replaceAll('>','&gt;'),options=m=>courses.map(([n],i)=>'<option value="'+i+'" '+(i==m?'selected':'')+'>'+n+'</option>').join('')
function agenda(){
$('view').innerHTML='<h1>Agenda</h1><p>Devoirs · Semaine de démonstration du 21 décembre</p><div class="filters"><input id="search" type="search" placeholder="Rechercher un devoir" oninput="query=this.value;timeline()"><select id="sub" aria-label="Matière" onchange="filterCourse=this.value;timeline()"><option value="all">Toutes les matières</option>'+options(-1)+'</select><select id="status" aria-label="Filtre" onchange="filterBy=this.value;timeline()"><option value="all">Tous</option><option value="todo">À faire</option><option value="ok">Faits</option></select><button class="primary" onclick="formWork()">+ Ajouter un devoir personnel</button></div><div id="timeline"></div>'
$('search').value=query;$('sub').value=filterCourse;$('status').value=filterBy;subjectPicker($('sub'));timeline()}
function timeline(){let date=''
$('timeline').innerHTML=work.filter(w=>(filterCourse==='all'||w.m==filterCourse)&&(filterBy==='all'||!!w.done===(filterBy==='ok'))&&(courses[w.m][0]+' '+w.t).toLowerCase().includes(query.toLowerCase())).sort((a,b)=>a.d.localeCompare(b.d)).map(w=>{
let n=date!==w.d;date=w.d;return '<div class="dayrow"><div>'+(n?'<strong>'+(date==='2026-12-21'?'Pour aujourd’hui':date==='2026-12-22'?'Pour demain':'Pour le')+'</strong><br>'+dateName(date):'')+'</div><article class="sheet homework" style="--color:'+prefs(w.m).color+'"><div><b>'+badge(w.m)+courses[w.m][0]+'</b><p>'+safe(w.t)+'</p><div class="choices"><small>Devoir personnel</small><button onclick="formWork('+w.id+')">Modifier</button><button onclick="removeWork('+w.id+')">Supprimer</button></div></div><div>'+dateName(date)+'<button class="choice" onclick="toggleWork('+w.id+')">'+(w.done?'✓ Fait · Annuler':'Déclarer fait')+'</button></div></article></div>'}).join('')||'<p>Aucun devoir à afficher.</p>'}
function storeWork(){try{localStorage.memoraWork=JSON.stringify(work)}catch{}timeline()}
function toggleWork(id){let w=work.find(x=>x.id===id);w.done=!w.done;storeWork()}
function removeWork(id){if(confirm('Supprimer ce devoir ?')){work=work.filter(x=>x.id!==id);storeWork()}}
function formWork(id){let w=work.find(x=>x.id===id)||{id:Date.now(),m:0,t:'',d:'2026-12-21'}
$('detail').innerHTML='<form id="wf"><h2>Devoir personnel</h2><select aria-label="Matière" id="wm">'+options(w.m)+'</select><input aria-label="Pour le" type="date" id="wd" required value="'+w.d+'"><textarea id="wt" required placeholder="Consigne">'+safe(w.t)+'</textarea><button type="button" class="choice" onclick="this.closest(\'dialog\').close()">Annuler</button><button class="primary">Enregistrer</button></form>'
subjectPicker($('wm'));$('wf').onsubmit=e=>{e.preventDefault();if(!$('wt').value.trim())return;Object.assign(w,{t:$('wt').value.trim(),m:+$('wm').value,d:$('wd').value});if(!id)work.push(w);$('detail').close();filterCourse=filterBy='all';query='';storeWork();agenda()};$('detail').showModal()}
let grab=null
function calendar(i){
let plan=i===1,key=i+'-'+term,dt=n=>new Date(2026,11,21+7*term+n),fmt=n=>dt(n).toLocaleDateString('fr-FR',{day:'numeric',month:'short'}),days=weekday<0?[0,1,2,3,4,5,6]:[weekday]
if(!events[key])events[key]=term?[]:(plan?[[0,0,0],[0,2,8],[0,4,2],[1,1,1],[1,3,3],[2,0,5],[2,3,4],[3,2,0],[4,1,6],[5,4,7]]:[[0,0,4],[0,1,0],[0,2,9],[0,3,1],[0,4,3],[1,0,5],[1,1,3],[1,3,8],[1,4,0],[2,0,6],[2,1,2],[2,2,6],[3,0,1],[3,2,0],[3,4,8],[4,0,1],[4,2,5],[4,4,7]]).map(([d,r,m],id)=>({d,r,m,id}))
let items=events[key],hours=['8 h','9 h','10 h','11 h','14 h','15 h','16 h']
$('view').innerHTML='<div class="line"><h1>'+titles[i]+'</h1><div class="tabs"><button class="'+(weekday<0?'on':'')+'" onclick="weekday=-1;calendar(page)">Semaine</button><button class="'+(weekday>=0?'on':'')+'" onclick="weekday=0;calendar(page)">Jour</button></div></div><div class="filters"><button class="choice" onclick="stepDate(-1)">‹</button>'+(weekday<0?fmt(0)+' – '+fmt(6):fmt(weekday))+'<button class="choice" onclick="stepDate(1)">›</button><button class="choice" onclick="term=0;weekday=-1;calendar(page)">Aujourd’hui</button></div><p>'+(plan?'Glisse un J ou sélectionne-le puis choisis une case libre.':'Sélectionne un jour pour le voir en détail. ✎ indique une évaluation.')+'</p><div class="scroll"><div class="week" style="--cols:'+days.length+';min-width:'+(days.length===1?260:835)+'px">'+(plan?'':'<span></span>')+days.map(d=>'<button class="dow" onclick="weekday='+d+';calendar(page)">'+dt(d).toLocaleDateString('fr-FR',{weekday:'short'})+'<b>'+dt(d).getDate()+'</b></button>').join('')+hours.slice(0,plan?6:7).map((h,r)=>(plan?'':'<small>'+h+'</small>')+days.map(d=>{
let a=items.find(t=>t.d===d&&t.r===r)
if(!a)return '<div class="cell" '+(plan?'role="button" tabindex="0" onkeydown="if(event.key===\'Enter\')this.click()" onclick="moveJ('+d+','+r+')" ondragover="event.preventDefault()" ondrop="event.preventDefault();moveJ('+d+','+r+')"':'')+'></div>'
let m=a.m;return '<div class="cell"><button style="--color:'+prefs(m).color+'" class="event" '+(plan?'draggable="true" ondragstart="pick(this,'+a.id+');event.dataTransfer.setData(\'text/plain\',\''+a.id+'\')" onclick="pick(this,'+a.id+')"':'onclick="year=String(2026);subject('+m+')"')+'><small>'+badge(m)+(plan?'J'+intervals[(a.id+2)%7]:h+(a.id===8?' · ✎ Évaluation':''))+'</small><b>'+(plan?lessons[m][2]:courses[m][0])+'</b><small>'+(plan?courses[m][0]:'Salle '+(101+m*2))+'</small></button></div>'}).join('')).join('')+'</div></div>'+(items.length?'':'<p>Aucun élément pour cette semaine de démonstration.</p>')
$('view').querySelector('.week').style.gridTemplateColumns=(plan?'':'43px ')+'repeat('+days.length+',minmax(0,1fr))';grab=null}
function stepDate(v){if(weekday<0)term+=v;else{weekday+=v;if(weekday<0){weekday=6;term--}else if(weekday>6){weekday=0;term++}}calendar(page)}
function pick(b,id){document.querySelector('.picked')?.classList.remove('picked');grab=id;b.classList.add('picked')}
function moveJ(d,r){if(grab==null)return;let list=events['1-'+term],a=list.find(x=>x.id===grab);if(a.d!==d&&list.filter(x=>x.d===d).length>=4&&!confirm('Tu dépasses ton plafond de 4 J. Déplacer quand même ?'))return;a.d=d;a.r=r;try{localStorage.memoraEvents=JSON.stringify(events)}catch{}calendar(1)}

function subjectPicker(select){
 if(!select || !HTMLElement.prototype.showPopover)return
 const trigger=document.createElement('button'),list=document.createElement('div')
 trigger.type='button'
 trigger.className='subjectTrigger'
 list.className='subjectMenu'
 list.id='choices-'+select.id
 list.popover='auto'
 list.setAttribute('role','listbox')
 list.setAttribute('aria-label','Matière')
 trigger.setAttribute('aria-haspopup','listbox')
 trigger.setAttribute('aria-controls',list.id)
 trigger.setAttribute('aria-expanded','false')
 const opts=Array.from(select.options)
 function fill(el,opt){
   el.innerHTML=opt.value==='all'?'':drawing(Number(opt.value))
   el.querySelector('svg')?.setAttribute('aria-hidden','true')
   el.append(document.createTextNode(opt.text))
 }
 const rows=opts.map((opt,i)=>{
   const row=document.createElement('div')
   fill(row,opt)
   row.tabIndex=-1
   row.setAttribute('role','option')
   if(opt.value==='all')row.className='allSubjects'
   row.onclick=()=>{
     list.hidePopover()
     trigger.focus({preventScroll:true})
     if(select.selectedIndex===i)return
     select.selectedIndex=i
     select.dispatchEvent(new Event('input',{bubbles:true}))
     select.dispatchEvent(new Event('change',{bubbles:true}))
   }
   list.append(row)
   return row
 })
 function sync(){
   fill(trigger,opts[select.selectedIndex])
   trigger.setAttribute('aria-label','Matière, '+select.selectedOptions[0].text)
   rows.forEach((row,i)=>row.setAttribute('aria-selected',String(i===select.selectedIndex)))
 }
 select.addEventListener('change',sync)
 sync()
 select.after(trigger)
 ;(select.closest('form')||select.parentElement).append(list)
 select.style.display='none'
 trigger.popoverTargetElement=list
 list.addEventListener('beforetoggle',e=>trigger.setAttribute('aria-expanded',String(e.newState==='open')))
 list.addEventListener('toggle',()=>{
   if(!list.matches(':popover-open'))return
   const r=trigger.getBoundingClientRect(),h=list.offsetHeight
   list.style.left=Math.max(10,Math.min(innerWidth-list.offsetWidth-12,r.left))+'px'
   list.style.top=Math.max(10,Math.min(innerHeight-h-12,r.bottom+8+h>innerHeight-12&&r.top>h+18?r.top-h-8:r.bottom+8))+'px'
   rows[select.selectedIndex].focus()
 })
 trigger.onkeydown=e=>{
   if(['ArrowDown','ArrowUp'].includes(e.key)){e.preventDefault();list.showPopover()}
 }
 list.onkeydown=e=>{
   const i=rows.indexOf(document.activeElement)
   const step=getComputedStyle(list).gridTemplateColumns.split(' ').length
   const next={Home:0,End:rows.length-1,ArrowRight:i+1,ArrowLeft:i-1,ArrowUp:i-step,ArrowDown:i+step}
   if(e.key==='Tab'){list.hidePopover();trigger.focus();return}
   if(e.key==='Enter'||e.key===' '){e.preventDefault();rows[i]?.click();return}
   if(e.key in next){e.preventDefault();rows[Math.max(0,Math.min(rows.length-1,next[e.key]))].focus()}
   else if(e.key.length===1)rows[opts.findIndex(o=>o.text.toLowerCase().startsWith(e.key.toLowerCase()))]?.focus()
 }
}
