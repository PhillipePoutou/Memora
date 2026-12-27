const levels=[0,1,3,7,15,30,60,100],limits=[0,50,60,70,80,90,95,97];
function nextStep(course,day,score,prior=[],load=()=>0){
 let {level:k,recover=null}=course;
 if(!Number.isInteger(score)||score<0||score>100||k===null)throw Error('Score ou étape invalide');
 const next=(level,gap,why)=>({level,due:day+gap,recover,why});
 if(k===0)return next(1,1,'Premier rappel');
 if(score===0){recover=recover??k;return next(1,1,'Reprise quotidienne')}
 if(score<limits[k])return next(k,1,'Rattrapage');
 if(k===7)return {level:null,due:null,recover:null,why:'J fini'};
 if(recover!==null&&k<recover)return next(k+1,1,'Reprise quotidienne');
 recover=null;
 const base=levels[k+1]-levels[k];
 const recent=prior.filter(x=>x.level===k&&!x.demo).sort((a,b)=>a.day-b.day).slice(-5);
 const fails=recent.filter(x=>x.score<limits[k]).length;
 const factor=recent.length>=3?(fails>=2?.8:recent.every(x=>x.score>=limits[k]+3)?1.1:1):1;
 let gap=Math.round(base*factor);
 const bonus=score>=Math.min(100,limits[k]+20)?Math.ceil(base*.25):0;
 let best=gap+bonus;
 for(let d=best-1;d>=gap;d--)if(load(day+d)<load(day+best))best=d;
 return next(k+1,best,best>base?'Intervalle allongé':best<base?'Intervalle raccourci':'Intervalle normal');
}
if(typeof module!=='undefined')module.exports={nextStep};
