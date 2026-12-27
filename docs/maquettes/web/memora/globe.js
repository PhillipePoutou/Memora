let mountWorld=(()=>{
let surface,draw,spin=0
return function(host){
 if(!surface){
 surface=document.createElement('canvas');surface.width=surface.height=448
 surface.setAttribute('aria-hidden','true')
 draw=makePlanet(surface)
 }
 host.prepend(surface)
 let stamp=0
 draw(Math.floor(spin))
 return t=>{
 if(t-stamp<32)return
 if(stamp)spin=(spin+Math.min(t-stamp,80)*2048/23200)%2048
 stamp=t;draw(Math.floor(spin))
 }
}
function makePlanet(surface){
// A seamless map of flowing cloud belts, sampled by longitude on a tilted sphere.
const map=new Uint8Array(2048*512),sin=Math.sin,cos=Math.cos,pi=Math.PI
const clamp=x=>Math.max(0,Math.min(x,1))
// Same layered noise as the nebula, wrapped periodically at the date line.
let seed=79
const field=Float32Array.from({length:65536},()=> (seed=seed*16807%2147483647)/2147483647)
function mist(x,y){
 let sum=0,amp=.52
 for(let k=0;k<6;k++){
 const a=Math.floor(x),b=Math.floor(y),p=a+256*b
 let u=x-a,v=y-b;u*=u*(3-2*u);v*=v*(3-2*v)
 sum+=amp*(((1-u)*field[p&65535]+u*field[(p+1)&65535])*(1-v)+v*((1-u)*field[(p+256)&65535]+u*field[(p+257)&65535]))
 const t=x;x=x*1.7-y*1.2;y=t*1.2+y*1.7;amp*=.51
 }
 return sum-.5
}
for(let j=0;j<512;j++)for(let i=0;i<2048;i++){
 const u=i*pi/1024,v=(j/512-.5)*pi
 let w=v+.085*sin(3*u+v*5)+.043*sin(6*u-4*v)+.033*sin(u*2+9*v)
 const x=4*sin(u)+1.2*cos(u),y=w*5+2*cos(u)
 const fog=mist(x+18,y+42)
 let q=w+.135*fog+.026*sin(10*u+14*w)+.013*sin(16*u-7*w)
 const a=sin(q*14+sin(u*3+q*6)*.6),b=sin(q*32+sin(7*u+4*w)),c=sin(59*q+.45*sin(u*9))
 const dust=mist(x*4+fog*4,11*q+3*cos(u)+fog*3)
 const band=.48+.16*a+.073*b+.035*c+.075*sin(2*u+4*q)+.055*sin(8*q)+.53*fog+.57*dust+.12*(field[(j*1811+i)&65535]-.5)
 map[j*2048+i]=Math.round(255*clamp(band))
}
function palette(cols){
 const out=new Uint32Array(65536),C=cols.map(h=>h.match(/../g).map(x=>parseInt(x,16)))
 for(let i=0;i<65536;i++){
 let k=clamp((i>>8)/255*1.17-.15+((i&255)/255-.5)*.48)*6,n=Math.min(5,Math.floor(k)),p=k-n
 const rgb=C[n].map((x,j)=>Math.round(x+(C[n+1][j]-x)*p))
 out[i]=0xff000000|rgb[0]|rgb[1]<<8|rgb[2]<<16
 }return out
}
const lut=palette(['09091f','161136','312063','5532a0','8860db','b395f7','def1ff'])
function globe(canvas){
 const ctx=canvas.getContext('2d'),n=canvas.width,img=ctx.createImageData(n,n),pix=new Uint32Array(img.data.buffer)
 const index=new Uint32Array(n*n),uv=new Uint32Array(n*n),light=new Uint16Array(n*n)
 let count=0
 for(let y=0;y<n;y++)for(let x=0;x<n;x++){
 const X=2*(x+.5)/n-1,Y=2*(y+.5)/n-1,Z=Math.sqrt(1-X*X-Y*Y)
 if(!Z)continue
 let a=X*.9063078-Y*.4226183,b=Y*.9063078+X*.4226183
 let latitude=Math.asin(b*.983844+Z*.17903),longitude=Math.atan2(a,Z*.983844-b*.17903)
 let l=clamp(.325+.45*(-X*.64-Y*.77+Z*.26)+.21*Math.pow(1-Z,3))
 index[count]=y*n+x;uv[count]=Math.min(511,Math.floor((latitude/pi+.5)*512))*2048+(Math.floor(longitude*1024/pi)&2047)
 light[count++]=Math.floor(l*255)<<8
 }
 return angle=>{
 for(let j=0;j<count;j++){
 let t=uv[j]
 pix[index[j]]=lut[light[j]+map[(t&~2047)+((t+angle)&2047)]]
 }
 ctx.putImageData(img,0,0)
 }
}
return globe(surface)
}
})()
