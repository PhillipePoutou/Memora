const lessons=[
['Arithmétique','Théorème de Thalès','Calcul littéral','Fonctions linéaires'],
['Le récit autobiographique','Les figures de style','Les subordonnées','La poésie engagée'],
['Global Citizen','Le prétérit','La voix passive','Le discours indirect'],
['Les ions','La masse et le poids','Gravitation universelle','Énergie cinétique'],
['Génétique','La biodiversité','Le système nerveux','Les défenses immunitaires'],
['La Première Guerre mondiale','Les régimes totalitaires','La Seconde Guerre mondiale','La France occupée']]
const motifs=['Règle et équerre','Livre et crayon','Dialogue','Fiole et atome','Microscope','Globe'],intervals=[0,1,3,7,15,30,60,100],starts=[87,46,16,2]
let flat=false,draft,editing,current=-1,uploading=false
let custom={}
try{custom=JSON.parse(localStorage.memoraCovers||'{}')}catch{}
function prefs(i){return custom[year+'-'+i]||(year==='2026'&&custom[i])||{color:courses[i][3],pattern:i}}
function design(i){return drawing(i)}
function legacy(i){
if(i===0)return '<svg viewBox="0 0 200 200" fill="none" stroke="white">'+Array.from({length:24},(_,j)=>'<ellipse cx="100" cy="100" rx="91" ry="38" transform="rotate('+j*7.5+' 100 100)" stroke-opacity=".72"/>').join('')+'</svg>'
return icon(courses[i][2])}
function cover(i,d){return '<span class="binder" style="--color:'+d.color+'"><span class="art" '+(d.photo?'style="background-image:url('+d.photo+')"':'')+'>'+(d.photo?'':design(d.pattern))+'</span><span class="sticker">'+String(i+1).padStart(2,'0')+'</span><span class="name">'+courses[i][0]+'</span></span>'}
function displayBooks(){lucide.createIcons();if(!paused)document.querySelectorAll('.item,.sheet').forEach((el,k)=>el.animate([{opacity:0,transform:'perspective(900px) translateY(18px) rotateY(-12deg) scale(.96)'},{opacity:1,transform:'none'}],{duration:420,delay:45*k,fill:'backwards',easing:'ease-out'}))}
function library(cards=flat){
flat=cards;page=3;current=-1;styleNav(0);$('hint').textContent='';$('crumb').textContent='Memora　/　Bibliothèque'
$('view').innerHTML='<div class="line"><h1>Mes cours</h1>'+yearPick()+'</div><p>12 matières · 48 chapitres</p><div class="books '+''+'">'+courses.map(([m],i)=>'<article class="item"><button class="open" aria-label="Ouvrir '+m+'" onclick="subject('+i+')">'+cover(i,prefs(i))+'</button><div class="meta">4 chapitres</div><button class="edit" aria-label="Personnaliser '+m+'" title="Personnaliser la couverture" onclick="editor('+i+')">'+icon('paintbrush')+'</button></article>').join('')+'</div>';displayBooks()}
function dateAt(n){return new Date(+year,11,21+n).toLocaleDateString('fr-FR',{day:'numeric',month:'short'})}
function subject(i){
current=i;$('crumb').textContent='Mes cours　/　'+courses[i][0]
$('view').innerHTML='<button class="choice" onclick="library()">'+icon('arrow-left')+' Mes cours</button><div class="line" style="margin:18px 0"><h1>'+badge(i)+courses[i][0]+'</h1>'+yearPick().replace('library()','subject('+i+')')+'<button class="primary" onclick="editor('+i+')">'+icon('paintbrush')+' Couverture</button></div>'+'<h2>Sommaire · '+year+' – '+(+year+1)+'</h2>'+(year==='2026'?lessons[i]:previous[i].split('|')).map((t,k)=>{
let age=starts[k]+i,idx=year==="2025"?8:intervals.findIndex(n=>n>=age)
return '<article class="sheet"><button class="leaf" aria-expanded="'+(k===2)+'" onclick="expandLesson(this)"><b>0'+(k+1)+'</b><span><b>'+t+'</b><small>'+dateAt(-age)+'</small></span><em>'+(idx===8?'Terminé':'J'+intervals[idx])+'</em>'+icon('chevron-down')+'</button><div '+(k===2?'':'hidden')+'>'+chapterNotes(i,k)+'<div class="segment">'+intervals.map((j,l)=>'<span class="'+(l<idx?'past':l===idx?'due':'')+'">'+(l<idx?'✓ ':'')+'J'+j+'<small>'+dateAt(j-age)+'</small></span>').join('')+'</div></div></article>'}).join('')+'<p>✓ Terminé　 ·　 Violet = prochain J　 ·　 Dates simulées</p>';displayBooks();window.scrollTo(0,0)}
function expandLesson(b){let el=b.nextElementSibling;el.hidden=!el.hidden;b.setAttribute('aria-expanded',!el.hidden);if(!paused&&!el.hidden)el.animate([{opacity:0,transform:'translateY(-8px)'},{opacity:1,transform:'none'}],240)}
function editor(i){editing=i;draft={...prefs(i)};uploading=false;$('detail').innerHTML='<div class="line"><h2>Couverture</h2><button aria-label="Fermer" onclick="this.closest(\'dialog\').close()">'+icon('x')+'</button></div><div id="preview"></div><label>Couleur de la matière <input id="tint" type="color" value="'+draft.color+'" oninput="draft.color=this.value;previewCover()"></label><div class="choices">'+subjects.map(s=>s[1]).map((n,k)=>'<button title="'+n+'" aria-label="'+n+'" onclick="draft.pattern='+k+';delete draft.photo;previewCover()">'+drawing(k)+'</button>').join('')+'</div><label class="file">Image personnelle<input type="file" accept="image/png,image/webp,image/jpeg" onchange="readCover(this.files[0])"></label><p>Enregistrement local sur ce navigateur.</p><div id="msg"></div><div class="line"><button class="choice" onclick="draft={color:courses[editing][3],pattern:editing};previewCover()">Réinitialiser</button><button id="save" class="primary" onclick="saveCover()">Enregistrer</button></div>';previewCover();$('detail').showModal()}
function previewCover(){$('preview').innerHTML=cover(editing,draft);$('tint').value=draft.color;document.querySelectorAll('.choices button').forEach((b,k)=>b.classList.toggle('selected',!draft.photo&&draft.pattern===k));lucide.createIcons()}
async function readCover(f){if(!f)return;let old=draft;uploading=true;$('save').disabled=true;try{let bitmap=await createImageBitmap(f);if(old!==draft){bitmap.close();return;}let cv=document.createElement('canvas'),s=Math.min(1,850/Math.max(bitmap.width,bitmap.height));cv.width=bitmap.width*s;cv.height=bitmap.height*s;cv.getContext('2d').drawImage(bitmap,0,0,cv.width,cv.height);bitmap.close();draft.photo=cv.toDataURL('image/jpeg',.84);previewCover()}catch{if(old===draft)$('msg').textContent='Essaie une image PNG ou JPEG.'}finally{if(old===draft||!draft.photo){uploading=false;$('save').disabled=false}}}
function saveCover(){if(uploading)return;let next={...custom,[year+'-'+editing]:draft};try{localStorage.memoraCovers=JSON.stringify(next)}catch{$('msg').textContent='Stockage indisponible. Essaie une image plus petite.';return}custom=next;$('detail').close();if(current===-1)library();else subject(current)}

function readNotes(){
 try{return JSON.parse(localStorage.memoraCourseNotes||'{}')||{}}catch{return {}}
}
function chapterNotes(m,k){
 return Object.values(readNotes()).filter(v=>v.year===year&&v.m===m&&v.k===k).map(v=>{
 const block=document.createElement('details')
 block.className='lessonReminder'
 const head=document.createElement('summary')
 head.textContent=v.kind+' · '+v.date
 const body=document.createElement('p')
 body.textContent=v.text
 block.append(head,body)
 return block.outerHTML
 }).join('')
}
