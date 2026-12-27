// Compute a shallow curved lens from each silhouette. The filter samples
// the actual backdrop, leaving the colour and the engraving on top.
const lenses=new Map()
function normalMap(svg,key){
 if(lenses.has(key))return lenses.get(key)
 const job=new Promise(resolve=>{
  const copy=svg.cloneNode(true),n=240
  copy.querySelectorAll('.matte').forEach(el=>el.remove())
  copy.setAttribute('width',n);copy.setAttribute('height',n)
  copy.querySelectorAll('g path,g rect,g circle').forEach(p=>{
   if(p.getAttribute('fill')==='none')p.remove()
   else {p.setAttribute('fill','black');p.removeAttribute('fill-opacity')}
  })
  const im=new Image()
  im.onload=()=>{
   const a=document.createElement('canvas');a.width=a.height=n
   const c=a.getContext('2d')
   c.drawImage(im,0,0);const mask=a.toDataURL();c.clearRect(0,0,n,n);c.filter='blur(5px)';c.drawImage(im,0,0)
   const buf=c.getImageData(0,0,n,n),d=buf.data
   const at=(x,y)=>x<0||y<0||x>=n||y>=n?0:d[4*(y*n+x)+3]
   for(let y=0;y<n;y++)for(let x=0;x<n;x++){
    let j=4*(y*n+x),k=1.65*at(x,y)/255
    d[j]=128+k*(at(x+3,y)-at(x-3,y))
    d[j+1]=128+k*(at(x,y+3)-at(x,y-3))
   }
   for(let j=3;j<d.length;j+=4)d[j]=255
   c.putImageData(buf,0,0);resolve({mask,src:a.toDataURL()})
  }
  im.onerror=()=>resolve(null)
  im.src='data:image/svg+xml;charset=utf-8,'+encodeURIComponent(new XMLSerializer().serializeToString(copy))
 })
 lenses.set(key,job);return job
}
let lensNo=0
async function fitGlass(svg,key){
 if(!CSS.supports('backdrop-filter','url(#glass)'))return
 const map=await normalMap(svg,key)
 if(!map||!svg.isConnected)return
 const id='lens'+(++lensNo),pad=document.createElement('div')
 pad.className='lens';pad.setAttribute('aria-hidden','true')
 svg.after(pad)
 const filter=document.createElementNS('http://www.w3.org/2000/svg','filter')
 filter.id=id;filter.setAttribute('x','0%');filter.setAttribute('y','0%');filter.setAttribute('width','100%');filter.setAttribute('height','100%')
 filter.setAttribute('color-interpolation-filters','sRGB')
 filter.innerHTML='<feImage href="' + map.src + '" width="100%" height="100%" preserveAspectRatio="none" result="normal"/><feDisplacementMap in="SourceGraphic" in2="normal" scale="18" xChannelSelector="R" yChannelSelector="G"/>'
 svg.querySelector('defs').append(filter)
 function place(){
  pad.style.cssText='width:'+svg.clientWidth+'px;height:'+svg.clientHeight+'px;top:'+(svg.parentNode.clientHeight-svg.clientHeight-(svg.nextElementSibling.nextElementSibling?.offsetHeight||0)-(svg.closest('.card')?10:0))/2+'px;mask:url('+map.mask+') center/100% 100% no-repeat;backdrop-filter:url(#'+id+')'
  for(const attr of ['width','height'])filter.firstChild.setAttribute(attr,svg.clientWidth)
  filter.lastChild.setAttribute('scale',svg.clientWidth*.145)
 }
 place();new ResizeObserver(place).observe(svg)
}
document.querySelectorAll('.card .subjectArt').forEach((el,k)=>fitGlass(el,order[k]))
