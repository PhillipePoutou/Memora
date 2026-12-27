const $=q=>document.querySelector(q),dlg=$('dialog')
$('.brand').prepend(art())
const types=['Relief','Aplats','Contours']
let style=0,idx=0
const icons=memoraIcons.icons.filter(([name])=>name!=="Écho"),glyph=i=>memoraIcons.draw(memoraIcons.icons.indexOf(icons[i]),style)
function selectIcon(i){idx=i;render();if(!dlg.open)dlg.showModal()}
function render(){
 document.querySelectorAll('.toggle').forEach(t=>{if(!t.children.length)types.forEach((v,k)=>{let b=document.createElement('button');b.textContent=v;b.onclick=()=>{style=k;render()};t.append(b)})
 Array.from(t.children).forEach((b,k)=>b.setAttribute('aria-pressed',k===style))})
 $('nav').innerHTML=icons.map(([n],i)=>([4,10].includes(i)?'<hr>':'')+'<button aria-label="'+n+'" title="'+n+'" class="'+(idx===i?'active':'')+'" onclick="selectIcon('+i+')">'+glyph(i)+'<span>'+n+'</span></button>').join('')
 $('.grid').innerHTML=icons.map(([n,a],i)=>'<button class="card '+(idx===i?'on':'')+'" style="--c:'+a+'" onclick="selectIcon('+i+')">'+glyph(i)+'<span>'+n+'</span><i data-lucide="maximize-2"></i></button>').join('')
 $('.big').innerHTML=glyph(idx);$('h2').textContent=icons[idx][0]
 $('.download').href='data:image/svg+xml;charset=utf-8,'+encodeURIComponent($('.big').innerHTML)
 $('.download').download='Memora-'+icons[idx][0]+'-'+types[style]+'.svg'
 $('#size').innerHTML='<i data-lucide="panel-left"></i>'+(document.body.classList.contains('compact')?'Afficher les noms':'Icônes seules')
 lucide.createIcons()
}
$('#size').onclick=()=>{document.body.classList.toggle('compact');render()}
dlg.onclick=e=>{if(e.target===dlg){let r=dlg.getBoundingClientRect();if(e.clientX<r.left||e.clientX>r.right||e.clientY<r.top||e.clientY>r.bottom)dlg.close()}}
dlg.onkeydown=e=>{if(e.key==='ArrowRight'||e.key==='ArrowLeft')selectIcon((idx+(e.key==='ArrowRight'?1:icons.length-1))%icons.length)}
render()
