const looks=[
 ['B','Crépuscule','Prune, corail et nacre',['#32145C','#8745E8','#FF7468','#FFD49A'],'#402039',
 ['#381556','#793ecc','#ed686f','#ffb478'],['#fffdf3','#ffead8','#f9b9ae','#bc617e','#843f7c'],['#fff4ba','#ffaf56','#f44952'],['#ffeccc','#ff9560','#da2759'],'#e97449','#ffcf81'],
 ['C','Opale','Verre lilas et reflets glacier',['#121022','#A783FF','#89E9FF','#FFC0E5'],'#222839',
 ['#3b3856','#13142c','#121022','#33274b'],['#dffcff','#91b9ff','#9076d6','#524696','#2d295e'],['#f5fcff','#97eeff','#6851cd'],['#fff4ff','#ffbde6','#8278e8'],'#89e9ff','#ffc0e5'],
 ['E','Indigo','Indigo profond et lumière cyan',['#101637','#4338CA','#925AFF','#54E1EF'],'#172848',
 ['#22367d','#151856','#101637','#24499f'],['#bcbaff','#8661ff','#5b39ed','#3424bb','#180f71'],['#e3ffff','#54e1ef','#185ade'],['#e2cbff','#8d65ff','#3644e6'],'#40f4ff','#6052ff'],
 ['F','Pêche','Prune, lilas et rose pêche',['#411659','#B179FF','#FFAF82','#FF729D'],'#402438',
 ['#9b4788','#622766','#451450','#86255d'],['#ffe3ff','#ce9dff','#b179ff','#9650ce','#723697'],['#fff9ce','#ffb782','#ff729d'],['#ffebc5','#ffa574','#f34e86'],'#ffb986','#ff729d']
]
let serialEcho=0
function echoSVG(i){
 const [letter,name,,,bg,base,skin,one,two,accent,edge]=looks[i]
 const id='echo'+serialEcho+++'-',defs=[]
 function gradient(k,params,stops){
  const tag=params.startsWith('cx')?'radialGradient':'linearGradient'
  defs.push('<'+tag+' id="'+id+k+'" '+params+'>'+stops.map((s,n)=>'<stop offset="'+n/(stops.length-1)+'" stop-color="'+(s[0]==='#'?s:s[0])+'" stop-opacity="'+(typeof s==='string'?1:s[1])+'"/>').join('')+'</'+tag+'>')
  return 'url(#'+id+k+')'
 }
 const linear=(k,a,params='x1=".2" y1="0" x2=".73" y2="1"')=>gradient(k,params,a)
 const radial=(k,a,params='cx=".3" cy=".2" r=".86"')=>gradient(k,params,a)
 const path=(d,c,o=1)=>'<path d="'+d+'" fill="'+c+'" opacity="'+o+'"/>'
 const oval=(x,y,w,h,c,o=1)=>'<ellipse cx="'+x+'" cy="'+y+'" rx="'+w+'" ry="'+h+'" fill="'+c+'" opacity="'+o+'"/>'
 const haze=(k,x,y,w,h,c,o)=>oval(x,y,w,h,radial(k,[[c,o],[c,o*.47],[c,0]],'cx=".5" cy=".5" r=".5"'))
 const box='M128 3C183 3 210 2 232 24S253 73 253 128S254 210 232 232S183 253 128 253S46 254 24 232S3 183 3 128S2 46 24 24S73 3 128 3Z'
 const body='M47 132 C47 107 62 96 76 81 C99 55 123 34 154 47 C187 60 214 103 211 137 C209 165 186 172 162 191 C134 214 95 219 71 195 C57 182 47 157 47 132Z'
 const clip=(k,d,z)=>{defs.push('<clipPath id="'+id+k+'"><path d="'+d+'"/></clipPath>');return '<g clip-path="url(#'+id+k+')">'+z+'</g>'}
 const rim=(d,color,width)=>'<path d="'+d+'" stroke="'+color+'" stroke-width="'+width+'" fill="none"/>'
 const pearl=(key,x,y,r,palette)=>oval(x,y,r,r,radial(key,palette))+oval(x-r*.32,y-r*.56,r*.25,r*.105,'white',.52)
 let back=path(box,linear('base',base))+haze('corner',i===2?230:28,36,190,167,accent,[.23,.16,.44,.28][i])+haze('edge',192,249,164,132,edge,.49)
 if(i===1)back+=haze('pool',76,216,103,87,accent,.24)
 if(i===0)back+=path('M0 185Q60 193 129 143T256 122V258H0Z',linear('sunset',[['#ffa983',.05],['#ffaf86',.45]]))
 back+=haze('shadow',130,175,124,73,'#17092d',.74)+pearl('p',63,78,22,one)+pearl('q',187,178,25,two)
 let face=path(body,radial('skin',skin,'cx=".34" cy=".1" r=".97"'),i===1?.79:1)
 face+=haze('cheek',194,164,77,64,edge,i===1?.9:.58)+haze('temple',i===2?204:64,89,82,94,accent,[.18,.72,1,.29][i])
 if(i===1)face+=haze('prism',69,192,55,64,'#94ffff',.85)+haze('pink',160,55,58,50,'#ffc0e5',.84)
 if(i===2)face+=haze('blue',213,125,34,81,'#58fbff',.96)
 face+=path('M54 120Q115 16 168 58Q122 43 104 86Q89 116 54 120Z',linear('facet',[['#ffffff',.4],['#ffffff',0]]))
 face+=rim(body,linear('lip',[['#ffffff',.95],['#ffffff',.04],[edge,.65],['#fffaff',.66]]),i===1?6:4)
 if(i===3)for(const x of [81,174])face+=haze('blush'+x,x,146,20,11,'#ff649b',.92)
 const smile='M114 147Q127 161 141 147'
 const eyes=(c)=>oval(98,129,7.8,15.3,c)+oval(157,129,7.8,15.3,c)+rim(smile,c,7.5)
 face+='<g transform="translate(0 2)" opacity=".27">'+eyes(skin[4])+'</g>'+eyes('#fff')
 back+=clip('face',body,face)
 const bubble=radial('glass',[['#ffffff',.48],[one[1],.22],[two[1],.28],['#ffffff',.62]],'cx=".41" cy=".35" r=".69"')
 back+=oval(189,91,28,28,bubble)+'<circle cx="189" cy="91" r="28" fill="none" stroke="'+linear('ring',[['#ffffff',.96],['#ffffff',.1],['#ffffff',.78]])+'" stroke-width="1.8"/>'+L()
 function L(){return '<path d="M173 73Q179 68 184 68" stroke="white" opacity=".8" fill="none" stroke-width="3.6"/>'}
 back+=rim(box,linear('rim',[['#fff',.61],['#fff',.04],['#fff',.26]]),5)
 const result=clip('box',box,back)
 return '<svg xmlns="http://www.w3.org/2000/svg" width="1024" height="1024" viewBox="0 0 256 256" stroke-linecap="round" role="img" aria-label="Écho · '+name+'"><defs>'+defs.join('')+'</defs>'+result+'</svg>'
}
