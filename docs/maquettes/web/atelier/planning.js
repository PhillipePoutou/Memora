const dayMs=86400000,asDay=s=>Math.floor(Date.parse(s+'T00:00:00Z')/dayMs),dateISO=d=>new Date(d*dayMs).toISOString().slice(0,10),fmt=(d,opts={day:'numeric',month:'short'})=>new Date(d*dayMs).toLocaleDateString('fr-FR',{...opts,timeZone:'UTC'});
const today=asDay(new Date().toLocaleDateString('sv-SE',{timeZone:'Europe/Paris'}));
let courses,stored=true;
try{courses=JSON.parse(localStorage.getItem('mj-planning-1'))}catch{stored=false}
if(!courses)courses=tasks.map((v,i)=>{
 const level=levels.indexOf(+v.j.slice(1)),due=today-(i===0?1:0),start=due-levels[level];
 return {...v,start,due,level,why:'Révision',demo:true,history:levels.slice(0,level).map((j,l)=>({day:start+j,score:[0,59+i,68+i,77+i][l],level:l,demo:true}))}
});
function savePlan(){try{localStorage.setItem('mj-planning-1',JSON.stringify(courses))}catch{stored=false;alert('Stockage indisponible. Les séances resteront dans cet onglet uniquement.')}}
function refreshTasks(){
 tasks.splice(0,tasks.length,...courses.filter(c=>c.due!==null&&c.due<=today).sort((a,b)=>a.due-b.due));
 tasks.forEach((v,i)=>{v.j='J'+(today-v.start);v.urgent=v.due<today;v.slot=i%4});
 total=tasks.length+courses.filter(c=>c.history.some(h=>h.day===today)).length;
}
refreshTasks();
const subjectKey=c=>c.sub.trim().toLocaleLowerCase('fr');
function historyFor(c){return courses.filter(x=>subjectKey(x)===subjectKey(c)).flatMap(x=>x.history)}
function plan(c,d,s){return nextStep(c,d,s,historyFor(c),day=>courses.filter(x=>x!==c&&x.due===day).length)}
function record(c,score){
 const update=plan(c,today,score);
 c.history.push({level:c.level,day:today,score});Object.assign(c,update);savePlan()
}
function addCourse(v){
 let start=asDay(document.querySelector('#date').value);
 courses.push({...v,start,due:start,level:0,history:[],why:'Apprentissage',key:courses.length,exam:document.querySelector('#examdate').value});savePlan();refreshTasks();page='Agenda';mode='Semaine';shift=Math.floor((start-monday)/7)
}
const monday=today-((new Date(today*dayMs).getUTCDay()+6)%7);
function agenda(){
 let start=mode==='Jour'?today+shift:monday+shift*7,count=mode==='Jour'?1:7;
 if(mode==='Mois'){let d=new Date(today*dayMs);d.setUTCDate(1);d.setUTCMonth(d.getUTCMonth()+shift);start=d.getTime()/dayMs;d.setUTCMonth(d.getUTCMonth()+1);count=d.getTime()/dayMs-start}
 let items=[];
 courses.forEach((c,i)=>{
 c.history.forEach(h=>items.push({...h,c,i}));
 if(c.level!==null)items.push({day:c.due,c,i,level:c.level});
 });
 const period=fmt(start,{day:'numeric',month:'long',year:'numeric'})+(count>1?' – '+fmt(start+count-1):'');
 const rows=Array.from({length:count},(_,n)=>{
 let d=start+n,events=items.filter(a=>a.day===d);
 if(!events.length&&count>1)return '';
 return '<div class="planDay"><strong>'+(d===today?'Aujourd’hui':fmt(d,{weekday:'long'}))+'<small>'+fmt(d)+'</small></strong><div>'+ (events.map(a=>'<button class="rev" onclick="curve('+a.i+','+d+')"><b>J'+(d-a.c.start)+'</b><span>'+esc(a.c.name)+'<small>'+esc(a.c.sub)+'</small></span><em>'+(a.score!==undefined?a.score+' %'+(a.demo?' · démo':''):d<today?'En retard':a.c.why)+'</em></button>').join('')||'Aucune révision')+'</div></div>'}).join('');
 return head('Planning','Sélectionne un J pour voir la courbe du chapitre.',add)+card('Révisions',controls(['Jour','Semaine','Mois']).replace(/<strong id="caldate">.*?<\/strong>/,'<strong id="caldate">'+period+'</strong>')+'<div class="plans">'+(rows||'Aucun J prévu sur cette période.')+'</div><p class="notice">Seul le prochain J est fixé. Les autres dates dépendent de tes résultats.</p>')
}
function curve(i,day){
 const c=courses[i],h=c.history.find(x=>x.day===day),k=h?.level??c.level;
 modal('<div class="card-head"><span class="muted">'+esc(c.sub)+' · J'+(day-c.start)+' · '+fmt(day)+'</span><button class="cancel" id="cancel">Fermer</button></div><h2>'+esc(c.name)+'</h2><p class="notice">Palier J'+levels[k]+' · Seuil '+limits[k]+' %'+(h?' · '+(h.demo?'Exemple':'Auto-évaluation')+' '+h.score+' %':'')+'</p><div id="trace"></div><div id="sim"></div>');
 document.querySelector('.modal').classList.add('curve');
 if(c.level!==null){
 document.querySelector('#sim').innerHTML='<label for="try">Simuler un score au J'+(Math.max(today,c.due)-c.start)+' &nbsp; <output id="out"></output></label><input id="try" type="range" min="0" max="100" value="'+limits[c.level]+'"><p id="forecast"></p><p class="notice">Simulation sans enregistrement. Les points « démo » sont fictifs. La courbe relie les scores avant révision.</p>'+(tasks.includes(c)?'<button class="primary" id="beginJ">Réviser maintenant</button>':'');
 const slider=document.querySelector('#try');slider.oninput=()=>plot(c,day,+slider.value);slider.oninput();
 const go=document.querySelector('#beginJ');if(go)go.onclick=()=>review(tasks.indexOf(c))
 }else plot(c,day,null)
}
function plot(c,day,score){
 const d=Math.max(today,c.due??today),series=c.history.slice();
 if(score!==null){
 const r=plan(c,d,score);series.push({day:d,level:c.level,score,sim:true});
 document.querySelector('#out').textContent=score+' %';
 document.querySelector('#forecast').textContent=r.level===null?'J100 validé · classement dans J finis':r.why+' · J'+(r.due-c.start)+' le '+fmt(r.due)+' · seuil '+limits[r.level]+' %';
 if(r.level!==null)series.push({day:r.due,level:r.level})
 }
 let width=Math.max(500,series.length*76+60),x=i=>52+i*(width-84)/Math.max(1,series.length-1),y=s=>211-s*1.76;
 let svg='<svg width="'+width+'" height="253" viewBox="0 0 '+width+' 253" style="display:block;margin:auto;font:13px system-ui" fill="currentColor">';
 for(let p=0;p<=100;p+=25)svg+='<path d="M40 '+y(p)+'H'+(width-12)+'" stroke="var(--line)"/><text x="0" y="'+(y(p)+4)+'">'+p+'%</text>';
 series.forEach((v,j)=>{
 let a=series[j-1],X=x(j),Y=y(v.score),T=y(limits[v.level]),color=v.sim?'#ea9843':v.demo?'var(--muted)':'var(--accent)';
 if(j)svg+='<path d="M'+x(j-1)+' '+y(limits[a.level])+' L'+X+' '+T+'" stroke="var(--goal)" stroke-width="2" stroke-dasharray="4 4"/>';
 svg+='<circle cx="'+X+'" cy="'+T+'" r="4" fill="var(--goal)"/>';
 if(v.score!==undefined){
 if(j)svg+='<path d="M'+x(j-1)+' '+y(a.score)+' L'+X+' '+Y+'" stroke="'+color+'" stroke-width="3" '+(v.sim?'stroke-dasharray="5 5"':'')+'/>';
 svg+='<circle cx="'+X+'" cy="'+Y+'" r="5" fill="'+color+'"/><text text-anchor="middle" x="'+X+'" y="'+(Y-12)+'">'+v.score+'%</text>'
 }
 svg+='<text x="'+X+'" y="238" text-anchor="middle" font-weight="'+(day===v.day?800:400)+'">J'+(v.day-c.start)+'</text>'
 });
 document.querySelector('#trace').innerHTML='<div class="legend"><span>● Saisi</span><span>● Démo</span><span>● Seuil</span><span>● Simulation</span></div><div class="plot">'+svg+'</svg></div>';
 const el=document.querySelector('.plot');el.scrollLeft=x(Math.max(0,series.findIndex(v=>v.day===day)))-el.clientWidth/2
}
