(()=>{
const labels=["Aujourd’hui","Planning","Emploi du temps","Évaluations","Flashcards","Fiches mémo","J finis","Statistiques","Réglages"]
const line=[
'M3 10 12 2.7 21 10V19Q21 21 19 21H15V14H9V21H5Q3 21 3 19Z',
'M5 5H19Q21 5 21 7V19Q21 21 19 21H5Q3 21 3 19V7Q3 5 5 5ZM8 3V7M16 3V7M3 10H21M8 14H9M13 14H14M8 17.5H9',
'M12 2.5a9.5 9.5 0 1 1-.01 0M12 6.5V12L16 14',
'M8 5H6Q4 5 4 7V19Q4 21 6 21H18Q20 21 20 19V7Q20 5 18 5H16M8 3H16V7H8ZM8.5 14L11 16.5 16 11.5',
'M6 19L4 18Q2 18 2.5 16L5 5Q5.5 3 7 3.5L15 5M10 6H20Q21 6 21 8V19Q21 21 19 21H10Q8 21 8 19V8Q8 6 10 6ZM15 9.5L12 14H17L14 17.5',
'M6 3H16L21 8V19Q21 21 19 21H6Q4 21 4 19V5Q4 3 6 3ZM15 3V9H21M8 12H16M8 16H13',
'M3 9V6Q3 4 5 4H10L12 7H19Q21 7 21 9V18Q21 20 19 20H5Q3 20 3 18ZM9 14L11 16 15 12',
'M3 20H21M5 16V12M12 16V4M19 16V8',
'M9.6 3H14.4L15 5.6 17 6.8 19.5 6 22 10 20 12 20 13 22 15 19.5 19 17 18 15 19 14.4 21.5H9.6L9 19 7 18 4.5 19 2 15 4 13 4 12 2 10 4.5 6 7 6.8 9 5.6ZM12 9a3.4 3.4 0 1 1-.01 0']
const palette=['#b699ff #6730ec','#ffaaa2 #ef364f','#88daff #2461eb','#ffdf77 #f18a13','#75f6dc #05af91','#ff99d9 #de4195','#c6f97c #39b460','#cadaff #647bb0','#fff #d9e3ff']
function icon(i,color){
if(!color)return '<svg viewBox="0 0 24 24" fill="none" stroke="#15151c" stroke-width="1.85"><path d="'+line[i]+'"/></svg>'
const f=n=>'url(#g'+n+')',p=(d,n)=>'<path fill="'+(typeof n=='number'?f(n):n)+'" d="'+d+'"/>',r=(x,y,w,h,b,n)=>'<rect x="'+x+'" y="'+y+'" width="'+w+'" height="'+h+'" rx="'+b+'" fill="'+(typeof n=='number'?f(n):n)+'"/>',o=(x,y,a,n)=>'<circle cx="'+x+'" cy="'+y+'" r="'+a+'" fill="'+(typeof n=='number'?f(n):n)+'"/>'
let shapes=[
r(6,15,28,21,5,0)+p('M3 17 17 4Q20 1 23 4L37 17Q40 23 34 23L20 11 6 23Q0 23 3 17','#5123bf')+p('M3 15 17 3Q20 0 23 3L37 15Q40 21 34 21L20 10 6 21Q0 21 3 15',0)+p('M15 36V28A5 5 0 0 1 25 28V36',8)+o(20,18,3,3),
r(3,7,34,30,6,7)+r(3,6,34,28,6,8)+p('M3 16V11Q3 5 9 5H31Q37 5 37 11V16Z',1)+r(10,2,4,9,2,'#48365f')+r(26,2,4,9,2,'#48365f')+[10,18,26].map(x=>r(x,20,5,4,1,7)+r(x,26,5,4,1,x==18?1:7)).join(''),
o(20,21,18,'#2750ce')+o(20,19,18,2)+o(20,19,13,8)+'<path d="M20 10V19L27 23" stroke="#28396d" stroke-width="3.6" fill="none"/>'+o(20,19,2.4,1),
r(5,5,30,33,5,3)+r(9,9,22,25,3,8)+r(13,2,14,9,3,7)+'<path d="M14 22L18 26 26 17" stroke="#16b783" stroke-width="4" fill="none"/>',
'<g transform="rotate(-16 17 20)">'+r(5,4,24,30,5,0)+'</g><g transform="rotate(12 23 21)">'+r(12,6,23,30,4,'#066c90')+r(12,4,23,30,4,4)+p('M25 8 16 21H22L20 30 31 16H25Z',8)+'</g>',
r(6,4,29,33,5,5)+r(11,7,21,26,3,8)+[10,18,26].map(y=>r(3,y,9,4,2,7)).join('')+r(15,13,13,3,1,5)+r(15,20,10,3,1,7),
p('M3 30V9Q3 5 7 5H16L20 10H32Q36 10 36 15V31Z',3)+r(7,12,26,18,3,8)+p('M2 19Q2 15 6 15H35Q39 15 38 20L36 32Q35 36 31 36H9Q4 36 4 32Z',6)+'<path d="M14 25L18 29 26 21" fill="none" stroke="white" stroke-width="4"/>',
r(3,19,10,17,3,2)+r(15,4,10,32,3,0)+r(27,12,10,24,3,5),
Array.from({length:8},(_,j)=>'<g transform="rotate('+45*j+' 20 20)">'+r(15,1,10,17,3,7)+'</g>').join('')+o(20,20,15,7)+o(20,20,8,'#536685')+o(20,21,6,8)]
return '<svg class="toon" viewBox="0 0 40 40">'+shapes[i]+'</svg>'}
document.querySelector('defs').innerHTML=palette.map((s,i)=>'<linearGradient id="g'+i+'" x2="25%" y2="100%"><stop stop-color="'+s.split(' ')[0]+'"/><stop offset="1" stop-color="'+s.split(' ')[1]+'"/></linearGradient>').join('')
window.menuIcon=icon})()
