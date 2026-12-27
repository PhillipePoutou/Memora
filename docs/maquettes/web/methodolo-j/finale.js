let finale=0;
const names=['Galaxie','Éclipse','Phénix'];
function chooseEnd(i){window.scrollTo({top:0,behavior:'instant'});finale=i;preview=tasks.length>0;render()}
function choices(){
return '<div class="ends" role="group" aria-label="Animations de fin">'+names.map((n,i)=>'<button aria-pressed="'+((preview||!tasks.length)&&finale===i)+'" onclick="chooseEnd('+i+')">'+n+'</button>').join('')+'</div>'+(preview?'<button onclick="preview=false;window.scrollTo(0,0);render()">Retour à ma séance</button>':'')
}
function cinematic(area,reduced){
 const c=document.createElement('canvas');c.className='sky';area.append(c);
 const label=document.createElement('div');label.className='endtext';label.innerHTML='<b>Tous les J sont faits !</b><button onclick="chooseEnd(finale)">↻ Rejouer</button>';area.append(label);
 let seed=217;function rnd(){seed=(seed*16807)%2147483647;return seed/2147483647}
 const ctx=c.getContext('2d'),pi=Math.PI,tau=2*pi,s=Math.sin,co=Math.cos,cl=x=>Math.max(0,Math.min(1,x)),ease=x=>cl(x)**2*(3-2*cl(x)),mix=(a,b,u)=>a+(b-a)*u;
 const dots=Array.from({length:5200},(_,i)=>[rnd(),rnd(),rnd(),rnd(),rnd()]);
 const colors=['#b491ff','#86dcff','#ffd9ff','#ffc384','#fb8fd4','#ffffff'];
 function glow(x,y,r,col,a){if(r<.1||a<=0)return;let g=ctx.createRadialGradient(x,y,0,x,y,r);g.addColorStop(0,col);g.addColorStop(.38,col+'66');g.addColorStop(1,col+'00');ctx.globalAlpha=cl(a);ctx.fillStyle=g;ctx.fillRect(x-r,y-r,r*2,r*2)}
 function star(x,y,r,col,a){ctx.globalAlpha=cl(a);ctx.fillStyle=col;ctx.fillRect(x-r/2,y-r/2,r,r)}
 function line(x,y,X,Y,col,a,w=1){ctx.globalAlpha=cl(a);ctx.strokeStyle=col;ctx.lineWidth=w;ctx.beginPath();ctx.moveTo(x,y);ctx.lineTo(X,Y);ctx.stroke()}
 function flare(x,y,r,a){glow(x,y,r*1.6,'#ad94ff',a);line(x-r,y,x+r,y,'#ffffff',a,.8);line(x,y-r*1.5,x,y+r*1.5,'#ffffff',a,.8);star(x,y,2.4,'#ffffff',a)}
 const wing=[[0,5],[42,-38],[103,-56],[196,-134],[163,-58],[111,-24],[178,-51],[120,2],[75,12],[135,7],[66,40],[19,32],[0,5],[103,-56],[75,12],[42,-38],[19,32],[111,-24],[163,-58]];
 let paths=[wing,wing.map(([x,y])=>[-x,y]),[[0,5],[-15,-33],[0,-62],[26,-47],[7,-45],[0,5],[19,32],[0,82],[-19,32],[0,5]],[[19,32],[45,101],[0,82],[-45,101],[-19,32],[0,144],[19,32]]];
 let edges=paths.flatMap(p=>p.slice(1).map((b,i)=>[p[i],b]));
 let start=performance.now(),W,H,elapsed=0;
 function paint(now){
 elapsed+=Math.min(.055,Math.max(0,(now-start)/1000));start=now;
 const wide=finale!==1,t=reduced?6:elapsed,w=wide?innerWidth:area.clientWidth,h=wide?innerHeight:area.clientHeight,d=Math.min(devicePixelRatio,wide?1.5:2),box=area.getBoundingClientRect();
 if(w!==W||h!==H){W=w;H=h;c.width=w*d;c.height=h*d}
 const k=finale===0?Math.min(area.clientWidth/555,area.clientHeight/475):wide?Math.min(area.clientWidth/(finale?425:555),area.clientHeight/(finale?405:356)):Math.min(w/505,h/460,1.35);ctx.setTransform(d,0,0,d,0,0);ctx.globalAlpha=1;ctx.globalCompositeOperation='source-over';ctx.fillStyle='#0c0a21';if(wide){ctx.clearRect(0,0,w,h);ctx.translate(box.left+box.width/2,box.top+box.height*.42)}else{ctx.fillRect(0,0,w,h);ctx.translate(w/2,h*.425)}ctx.globalCompositeOperation='lighter';
 if(finale!==0){glow(-w*.24,-h*.23,w*.51,'#542cbe',.25);glow(w*.32,h*.12,w*.42,'#27378b',.34);
 for(let i=0;i<320;i++){let [a,b,z,u]=dots[i];let x=(a-.5)*w,y=(b-.425)*h;if(i%33===0)flare(x,y,4+4*z,.45+.25*s(t+u*6));else star(x,y,.6+z*1.45,'#dcd7ff',.4+.28*s(t+u*12))}
 }ctx.scale(k,k);
 if(finale===0){
 // A continuous infall, ignition and expansion. One energy envelope
 // controls density and brightness so the core never collapses to a white square.
 const gather=ease(t/1.48),birth=ease((t-1.24)/2.75),ignite=Math.exp(-((t-1.52)**2)/.115)
 const fade=ease(t/.72),spin=.062*t+gather*1.35+birth*1.28
 ctx.rotate(-.30+.055*birth)
 ctx.scale(1,.63+.23*(1-gather))
 glow(0,0,254,'#5c39c7',.23*fade+.26*birth)
 glow(0,0,146,'#946bef',.17+.28*birth)
 for(let i=0;i<dots.length;i++){
 const [a,b,z,u,v]=dots[i],core=a<.19,field=i%7===0
 const delay=.32*u,flight=ease((t-1.24-delay)/(1.78+a*.96))
 const dist=core?6+a*121:28+Math.pow((a-.19)/.81,1.14)*301
 const radius=(1-gather)*(65+355*a)+(1-flight)*(8+z*13)+flight*dist
 const spread=(b+z+v-1.5)*(field?4:.36+.51*a)
 const phi=(i%2)*pi+spin+spread+5.88*a+1.6*(1-flight)+.14*s(2.4*a+.24*t)+(1-gather)*u*6.28
 const x=radius*co(phi),y=radius*s(phi)+(u-.5)*(10+26*a)*flight
 const col=core?'#ffd3a0':(a<.39?'#ffb5ce':field?'#aabaff':['#b79bff','#97cdff','#ffe7fc','#89baff'][i%4])
 const opacity=fade*(.24+.56*v)*(.12+.88*Math.min(1,radius/100))*(1-.65*a**5)
 if(i%8===0&&!core)glow(x,y,(6+14*z)*(.4+flight),col,opacity*.32)
 if(i%183===0&&!core)flare(x,y,3.8+2*s(t*1.4+i),opacity)
 else star(x,y,.43+v*1.04,col,opacity)
 }
 if(t>1.3&&t<4.2){
 for(let i=0;i<235;i++){
 const [a,b,z,u]=dots[i],p=cl((t-1.3-.22*u)/(1.3+b*1.3)),r=16+(1-(1-p)**2)*(230+470*z),angle=tau*a,tail=12*(1-p)+1
 line((r-tail)*co(angle),(r-tail)*s(angle),r*co(angle),r*s(angle),colors[i%6],.57*s(p*pi)**2,.9)
 }}
 glow(0,0,80+128*ignite,'#ffb58c',.38+ignite*.38)
 glow(0,0,34+37*ignite,'#ffe9cb',.8)
 glow(0,0,16+18*ignite,'#fffdf0',.95)
 ctx.scale(1,.085);glow(0,0,48+188*ignite,'#ffccaf',.23+.6*ignite)
 }else if(finale===1){
 const q=ease(t/3.2),x=365*(1-q),r=106;
 glow(0,0,240,'#ff815e',.56);glow(0,0,164,'#ffca73',1);
 for(let i=0;i<540;i++){let [a,b,z,u]=dots[i],angle=a*tau,outer=r+12+55*b*b*(.6+.3*co(angle*7+t)+.1*s(t*2+u));line(r*co(angle),r*s(angle),outer*co(angle+.026),outer*s(angle+.026),'#ffb572',.16*(1-z),1.4)}
 ctx.globalAlpha=1;ctx.fillStyle='#ffdeae';ctx.beginPath();ctx.arc(0,0,r,0,tau);ctx.fill();
 ctx.globalCompositeOperation='source-over';let g=ctx.createRadialGradient(x+28,28,12,x,0,r);g.addColorStop(0,'#090819');g.addColorStop(.89,'#131026');g.addColorStop(1,'#362755');ctx.fillStyle=g;ctx.beginPath();ctx.arc(x,0,r-3,0,tau);ctx.fill();
 ctx.globalCompositeOperation='lighter';let angle=3.65+cl((t-2.6)/2)*1.8;let X=co(angle)*r,Y=s(angle)*r;flare(X,Y,23,q);glow(X,Y,54,'#ffc079',q);line(X-80,Y,X+80,Y,'#ffe9cf',.56*q)
 }else{
 glow(0,0,204,'#7130de',.52);
 const rise=ease(t/2.5);
 for(let side of [-1,1]){
 ctx.save();ctx.scale(side,1);
 for(let j=0;j<17;j++){
 let a=j/16,tip=196-88*a,up=-136+172*a+13*s(t*2-a);
 ctx.globalAlpha=rise*(.42+.18*s(t*2+j));ctx.beginPath();ctx.moveTo(0,12);ctx.quadraticCurveTo(85,-48+74*a,tip,up);ctx.quadraticCurveTo(70,14+64*a,0,12);
 let g=ctx.createLinearGradient(0,0,tip,up);g.addColorStop(0,'#ffb45720');g.addColorStop(.68,j%2?'#ff536f90':'#9146ff94');g.addColorStop(1,'#ffd895');ctx.fillStyle=g;ctx.fill()}
 ctx.restore()}
 for(let i=0;i<540;i++){let [a,b,z,u]=dots[i],v=(a+t*.19)%1;star((b-.5)*410*v,140-v*305+20*s(u*6+t),1+z*2,i%2?'#ffbd74':'#ff8196',rise*Math.sin(v*pi))}
 glow(0,6,70,'#ff6735',rise*.9);
 const pt=(p)=>[p[0],p[1]+Math.abs(p[0])*.073*s(2*t)];
 edges.forEach(([a,b],i)=>{let [x,y]=pt(a),[X,Y]=pt(b),q=ease((t-.35-i*.036)/.88);line(x,y,mix(x,X,q),mix(y,Y,q),i%3?'#ffc38b':'#ff94bf',.85*q,1.4);flare(x,y,6+2*s(t+i),q)});
 for(let i=0;i<750;i++){let [a,b,z,u,v]=dots[i],edge=edges[i%edges.length],A=pt(edge[0]),B=pt(edge[1]),q=ease((t-u*1.3)/2.35),x=mix((a-.5)*950,mix(A[0],B[0],z),q),y=mix((b-.5)*540,mix(A[1],B[1],z),q);star(x+v*4,y+u*3,1+v,colors[i%5],.64)}
 flare(0,5,21,.85)
 }
 const show=ease((t-(finale===0?3.12:2.25))/.8);
 label.style.pointerEvents=show>.5?'auto':'none';label.style.opacity=show;label.style.transform='translateY('+12*(1-show)+'px)';
 if(!reduced)frame=requestAnimationFrame(paint)
 }
 paint(start);if(reduced){resizeSpaceObserver=new ResizeObserver(()=>paint(start));resizeSpaceObserver.observe(area)}
}
