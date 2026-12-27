const originalRender=render, picks={}, labChoices={}, flipState={}, hues=['#78b6ff','#c098ff','#5ed6b3','#fa8998']
const demos=[
['Mathématiques','Calcul littéral','Développer une expression','Que vaut 3(x + 4) ?','3x + 12','On multiplie chaque terme entre parenthèses par 3.','J7','Lundi · 9 h','16,5'],
['Anglais','Voix passive','Construire une phrase','Mets « They built the bridge » au passif.','The bridge was built by them.','Le complément devient sujet. On ajoute be au temps de départ et le participe passé.','J3','Mardi · 11 h','17'],
['SVT','Génétique','Comprendre les allèles','Qu’est-ce qu’un allèle ?','Une version d’un gène.','Deux personnes peuvent posséder des versions différentes du même gène.','J15','Jeudi · 14 h','15'],
['Français','Grammaire','Repérer les subordonnées','Dans « Je pense que tu as raison », quelle est la subordonnée ?','« que tu as raison »','Cette proposition complète le verbe penser.','J1','Vendredi · 10 h','18']]
const options=[[],['Semaine','File des J'],['Grille','Chronologie'],['Bibliothèque','Liste et détail'],['Échéances','Par matière'],['Paquets','Révision directe'],['Galerie','Carnet ouvert'],['Courbes','Par matière'],['Collection','Archives détaillées'],['Palettes','Réglages par matière']]
let route=0
function choose(k){labChoices[route]=k;render()}
function selectDemo(i){picks[route]=i;render();document.querySelector('.focusbox')?.scrollIntoView({block:'nearest',behavior:'smooth'})}
function flipDemo(b){let i=picks[5]||0;flipState[i]=!flipState[i];b.classList.remove('turned');void b.offsetWidth;b.classList.add('turned');b.innerHTML=face(i)}
function face(i){return '<small>'+demos[i][0]+' · '+(flipState[i]?'Verso':'Recto')+'</small>'+demos[i][flipState[i]?4:3]+'<small>Cliquer pour retourner</small>'}
function demo(){
const i=picks[route]||0,d=demos[i],b=labChoices[route],meta=(r,k)=>['',r[6]+' · '+['Aujourd’hui','Demain','Jeudi','Vendredi'][k],r[7]+(k===1?' · Évaluation':''),r[6]+' · '+r[2],['Dans 2 jours','Dans 4 jours','Dans 7 jours','Dans 9 jours'][k],['12 cartes','8 cartes','6 cartes','10 cartes'][k],'Fiche de synthèse',r[8]+' / 20','J100 validé','Couleur et difficulté'][route]
const tiles=demos.map((r,k)=>'<button style="--c:'+hues[k]+'" class="'+(b?(k===i?'selected':''):'leaf')+'" onclick="selectDemo('+k+')">'+(b?'':'<div class="crest"><b>'+['∑','Aa','ADN','É'][k]+'</b></div>')+'<small>'+r[0]+'</small><strong>'+r[1]+'</strong><small>'+meta(r,k)+'</small></button>').join('')
let body='<h2>'+d[1]+'</h2><p>'+d[0]+' · '+meta(d,i)+'</p>'
if(route===5)body+='<button class="face" onclick="flipDemo(this)">'+face(i)+'</button>'
else if(route===6)body+='<article class="sheet" contenteditable="true"><b>'+d[2]+'</b><p>'+d[5]+'</p><mark>'+d[4]+'</mark></article><small>Texte modifiable pour essayer la mise en page.</small>'
else if(route===9)body+='<label>Couleur de la matière <input type="color" value="'+hues[i]+'" onchange="hues['+i+']=this.value;render()"></label><label>Difficulté <input type="range" min="1" max="5" value="3"></label>'
else if(route===7)body+='<h2>'+d[8]+' / 20</h2><div class="bar" style="--c:'+hues[i]+'"><i style="width:'+parseFloat(d[8].replace(",","."))*5+'%"></i></div><p>Moyenne des évaluations de la matière</p>'
else if(route===4)body+='<h3>Évaluation blanche</h3><label>Difficulté <input type="range" min="1" max="5"></label><label>Nombre de questions <input type="range" min="3" max="20" value="8" oninput="this.nextElementSibling.value=this.value"><output>8</output></label><p>Exemple de question · '+d[3]+'</p>'
else body+='<h3>'+d[2]+'</h3><p>'+d[5]+'</p><div class="detail"><button class="act" onclick="picks[5]='+i+';page=navs[5][0];render()">Voir les flashcards →</button></div>'
return '<div class="'+(b?'duo':'')+'"><div class="'+(b?'rows':'atlas')+'">'+tiles+'</div><section class="focusbox">'+body+'</section></div>'
}
render=function(){
route=navs.findIndex(n=>n[0]===page)
if(route<1)return originalRender()
const b=labChoices[route]||0,classic=!b&&[1,2,7].includes(route)
if(classic)originalRender()
else{
cancelAnimationFrame(frame);resizeSpaceObserver?.disconnect();document.body.classList.remove('immersive');renderNav()
document.querySelector('#main').innerHTML=head(page,'Atelier Memora','<button id="modeSwitch" onclick="switchMode()"></button>');syncMode()
}
const lab=document.createElement('div');lab.className='lab'
lab.innerHTML='<div class="opts">'+options[route].map((s,k)=>'<button class="'+(k===b?'chosen':'')+'" onclick="choose('+k+')">'+(k?'B':'A')+' · '+s+'</button>').join('')+'<small>Maquette · données fictives</small></div>'+(classic?'':demo())
document.querySelector('main header').after(lab)
}
document.title='Memora · Atelier des interfaces'
