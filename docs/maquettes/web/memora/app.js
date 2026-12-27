const $=s=>document.getElementById(s),I=n=>'<i data-lucide="'+n+'"></i>',days=[1,3,7,14,30,60,100,180],names=['Éveil','Curiosité','Élan','Connexion','Croissance','Équilibre','Confiance','Maîtrise']
let chosen=0,stage=3,paused=matchMedia('(prefers-reduced-motion: reduce)').matches,score=60,celebrate=-10,clock=0
function theme(){document.body.classList.toggle('dark');controls()}
function toggle(){paused=!paused;controls()}
function controls(){let dark=document.body.classList.contains('dark');$('theme').innerHTML=I(dark?'sun':'moon');$('theme').ariaLabel=dark?'Thème clair':'Thème sombre';$('pause').innerHTML=I(paused?'play':'pause');$('pause').ariaLabel=paused?'Animer':'Pause';lucide.createIcons()}
let done=0
function setStage(i){stage=i;active=days[i];$('level').textContent=names[i];$('credit').textContent=days[i]+(i?' jours actifs':' jour actif');$('steps').innerHTML=days.map((j,k)=>'<button aria-label="'+j+' j" aria-pressed="'+(i===k)+'" class="'+(k<=i?'on ':'')+(k===i?'current':'')+'" onclick="setStage('+k+')">'+j+' j</button>').join('')}
const list=[['Maths','Factorisation','J3'],['Anglais','La voix passive','J7'],['SVT','Le système nerveux','J1'],['Français','Les subordonnées','J15']]
function review(){
$('mood').textContent=['Prêt à commencer','Curieux','Content','Joyeux','Aux anges !'][done]
$('progress').textContent=done+' / 4 J terminés'
$('content').innerHTML='<div class="tasks">'+list.map(([m,t,j],i)=>'<button '+(i<done?'disabled':'')+' onclick="completeTask('+i+')">'+I(i<done?'check-circle':'circle')+'<span>'+t+'</span><small>'+m+'</small><b>'+j+'</b></button>').join('')+'</div><button class="action" onclick="'+(done===4?'nextDay()':'completeTask(done)')+'">'+(done===4?'Simuler le jour actif suivant':'Simuler un J terminé')+I('arrow-right')+'</button>';lucide.createIcons()}
function completeTask(i){if(i<done||done>=4)return;list.splice(done,0,list.splice(i,1)[0]);done++;celebrate=clock;review()}
function nextDay(){done=0;let n=active+1;setStage(days.findLastIndex(d=>d<=n));active=n;$('credit').textContent=active+' jours actifs';review()}
let active=14
function reset(){done=0;setStage(0);review()}
showIcon();setStage(3);controls();review()
