// Stage 3D, run through plan_00046_review.cjs --fade. The three-way
// comparison is derived from the same camera, even during the moving sweep.
const fs = require('node:fs');
const path = require('node:path');
const linear = Array.from({length:256},(_,i)=>{
  const x=i/255;
  return x<=0.04045?x/12.92:((x+0.055)/1.055)**2.4;
});

// Subtract the same scene with selection off. Only measure where the nearer
// surface owns all four samples and the hidden reference has a clear signal.
function transmission(mask,now,gone,channel,alpha){
  let n=0, signal=0, observed=0, worst=0;
  for(let i=0;i<mask.length;i++){
    if(mask[i]!==4)continue;
    const j=i*4+channel;
    const delta=linear[gone.glow[j]]-linear[gone.off[j]];
    if(delta<0.08)continue;
    const actual=linear[now.glow[j]]-linear[now.off[j]];
    n++;
    signal+=delta;
    observed+=actual;
    worst=Math.max(worst,Math.abs(actual-(1-alpha)*delta));
  }
  return {n,ratio:n?observed/signal:null,worst};
}

// On clear or rear-only pixels the foreground halo should scale linearly.
// Measure its strongest channel where no foreground MSAA sample is occupied.
function foreground(mask,now,solid,front){
  const channel=front==='red'?0:2;
  let n=0,signal=0,observed=0;
  for(let i=0;i<mask.length;i++){
    if(mask[i]!==0)continue;
    const j=i*4+channel;
    const delta=linear[solid[front][j]]-linear[solid.off[j]];
    if(delta<0.08)continue;
    signal+=delta;
    observed+=linear[now[front][j]]-linear[now.off[j]];
    n++;
  }
  return {n,ratio:observed/signal};
}

module.exports=function fade(folder,save,pilot=false){
  const states=['off','red','cyan','blue','pair-cyan','pair-blue'];
  const opacity=[1,0.99275,0.84375,0.5,0.15625,0.00725,0];
  for(const scene of ['approach','reverse','near']){
    const read=name=>{
      const frames={};
      for(const state of states){
        const key=name+'-'+state;
        const file=path.join(folder,key+'.rgba');
        frames[state]=fs.readFileSync(file);
        save(key,file,frames[state]);
      }
      return frames;
    };
    const solid=read(scene+'-0'),hidden=read(scene+'-6');
    const steps=pilot?[3]:[1,2,3,4,5];
    for(const i of steps){
      const key=scene+'-'+i, now=read(key), moving=scene==='near';
      const before=moving?read(key+'-solid'):solid;
      const gone=moving?read(key+'-gone'):hidden;
      const mask=fs.readFileSync(path.join(folder,(moving?key+'-solid':scene+'-0')+'.coverage'));
      if(mask.length!==800*600)throw Error('Bad foreground mask '+key);
      for(const tint of ['cyan','blue']){
        const front=scene==='reverse'?tint:'red', rear=scene==='reverse'?'red':tint;
        const pair='pair-'+tint;
        if(!gone.off.equals(gone[front])||!gone[rear].equals(gone[pair]))throw Error('Hidden selection leaked '+key);
        if(before[front].equals(before.off)||before[pair].equals(before[rear]))throw Error('Missing opaque selection '+key);
        const result=transmission(mask,{off:now.off,glow:now[rear]},
          {off:gone.off,glow:gone[rear]},rear==='red'?0:2,opacity[i]);
        // Resolved sRGB8 bounds. Do not interpret absent overlap as zero transmission.
        if(!moving&&!result.n)throw Error('Missing transmission control '+key);
        if(result.n && (Math.abs(result.ratio-(1-opacity[i]))>0.01 || result.worst>0.015))
          throw Error('Unexpected transmission '+key+' '+JSON.stringify(result));
        const f=foreground(mask,now,before,front);
        if(!f.n || Math.abs(f.ratio-opacity[i])>0.015 || now[rear].equals(now[pair]))
          throw Error('Missing or incorrect foreground glow '+key+' '+JSON.stringify(f));
        console.log([key,tint,opacity[i],f.n,f.ratio,result.n,result.ratio,result.n?result.worst:null].join(','));
      }
    }
  }
};
