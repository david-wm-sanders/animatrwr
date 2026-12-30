// Build the offline Plan 46 reviewer from the supervised framebuffer dumps.
// node .agent/plans/ref/plan_00046_review.cjs target/gpu-benchmark/46a renders/outline-46
const fs = require('node:fs');
const path = require('node:path');
const {createHash} = require('node:crypto');
const {gzipSync} = require('node:zlib');
const [root, out, mode] = process.argv.slice(2);
const kernels = mode === '--blur';
const pair = mode === '--pair';
const previous = mode === '--ownership' ? process.argv[5] : undefined;
if(mode === '--ownership' && !previous)throw Error('Supply the original Stage 3C capture root');
const depth = mode === '--depth' || !!previous;
const palette = mode === '--palette';
const footprint = mode === '--footprint';
const review = mode === '--review';
const fade = mode === '--fade';
// The prior reviewer embeds the complete, independently measured Stage 3D frames.
// Reuse those bytes offline. No additional GPU work or dependency on the old build.
const prior = fade && process.argv[5] ? JSON.parse(fs.readFileSync(path.join(process.argv[5],'index.html'),'utf8')
  .split('const frames=')[1].split(';')[0]) : null;
const blend = mode === '--blend' || footprint || review;
const gpu = mode === '--selection' || kernels || pair || depth || palette || blend || fade;
const frames = {}, manifest = ['backend,graphics,frame,width,height,rgba_sha256'];
const baseline = fs.readFileSync(path.join(__dirname,'plan_00046_hashes.csv'),'utf8').trim().split(/\r?\n/);
function add(api,graphics,name,file,rgba=fs.readFileSync(file)) {
  if (rgba.length !== 800*600*4) throw Error(file);
  const hash = createHash('sha256').update(rgba).digest('hex');
  manifest.push([api,graphics,name,800,600,hash].join(','));
  frames[[api,graphics,name].join('-')] = gzipSync(rgba,{level:9}).toString('base64');
  return hash;
}

// Compare the pair against two independent single-glow captures. Only
// unobstructed background samples support recovery of full coverage from
// resolved sRGB. Partially covered edges need the sample tests in 3C.
function verifyPair(scene, {off,red,cyan,both}) {
  const linear = Array.from({length:256},(_,i)=>{
    const x=i/255;
    return x<=0.04045?x/12.92:((x+0.055)/1.055)**2.4;
  });
  const encode=x=>Math.round(255*(x<=0.0031308?12.92*x:1.055*x**(1/2.4)-0.055));
  const background=off.readUInt32LE(0);
  const disjoint=scene==='apart'||scene==='edge';
  let leftEdge=0, mixedMax=0;
  let overlap=0, wrongOrder=0, maxError=0, isolated=0;
  for(let i=0;i<off.length;i+=4){
    const base=off.readUInt32LE(i);
    const a=red.readUInt32LE(i)!==base, b=cyan.readUInt32LE(i)!==base;
    if(!a&&!b){
      if(both.readUInt32LE(i)!==base)throw Error(scene+' stray glow at '+i/4);
      continue;
    }
    if(i%(800*4)===0 && both.readUInt32LE(i)!==base)leftEdge++;
    if(disjoint && a && b)throw Error(scene+' unexpected overlap at '+i/4);
    if(!a||!b){
      const single=a?red:cyan;
      if(disjoint && both.readUInt32LE(i)!==single.readUInt32LE(i))throw Error(scene+' disjoint mismatch at '+i/4);
      for(let c=i;c<i+3;c++){
        const delta=Math.abs(both[c]-single[c]);
        if(base===background){
          if(delta>1)throw Error(scene+' isolated mismatch at '+i/4);
        }else{
          // A second contribution can disappear in the resolved single.
          // Report these separately for the per-sample comparison in 3C.
          mixedMax=Math.max(mixedMax,delta);
          if(delta>1)console.warn(scene+' edge '+(i/4%800)+','+Math.floor(i/3200)+' delta '+delta);
        }
      }
      isolated++;
      continue;
    }
    if(base!==background)continue;
    overlap++;
    const alpha=(image,c)=>(linear[image[i+c]]-linear[off[c]])/(1-linear[off[c]]);
    const r=alpha(red,0), g=alpha(cyan,1);
    // Red and cyan are orthogonal in linear RGB. Use the known
    // camera arrangement to choose the front actor independently.
    let reverseError=0;
    for(let c=i;c<i+3;c++){
      const overRed=linear[red[c]]+(1-r)*(linear[cyan[c]]-linear[off[c]]);
      const overCyan=linear[cyan[c]]+(1-g)*(linear[red[c]]-linear[off[c]]);
      const redFront=scene!=='panda';
      maxError=Math.max(maxError,Math.abs(both[c]-encode(redFront?overRed:overCyan)));
      reverseError=Math.max(reverseError,Math.abs(both[c]-encode(redFront?overCyan:overRed)));
    }
    if(reverseError>2)wrongOrder++;
  }
  console.log({scene,isolated,overlap,maxError,wrongOrder,mixedMax,leftEdge});
  if(!isolated || maxError>2 || (!disjoint && !wrongOrder))throw Error(scene+' composition');
  if(scene==='edge' && !leftEdge)throw Error('Missing clipped glow');
}

// Swapping cyan for blue can only remove green, even over another glow.
// Inspect resolved pixels here. Only the 3C.1 replay distinguishes MSAA lanes.
function verifyPalette(scene, images) {
  const {off,red,cyan,blue,'red-cyan':rc,'red-blue':rb}=images;
  if(red.equals(off) || cyan.equals(off) || blue.equals(off))throw Error(scene+' missing control');
  for(const [a,b] of [[cyan,blue],[rc,rb]]){
    if(a.equals(b))throw Error(scene+' missing palette difference');
    for(let i=0;i<a.length;i+=4){
      if(a[i]!==b[i] || a[i+2]!==b[i+2] || a[i+3]!==b[i+3] || a[i+1]<b[i+1])
        throw Error(scene+' unexpected channel change at '+i/4);
    }
  }
  if(scene.endsWith('cross-1')){
    const i=(384*800+394)*4;
    const rgb=image=>'#'+image.toString('hex',i,i+3);
    console.log(scene, [off,red,cyan,blue,rc,rb].map(rgb).join(' '));
    if(rc[i+1]===rb[i+1] || rc[i]===cyan[i])throw Error(scene+' missing leg overlap');
  }
}

// Compare resolved colours. Both palettes have red + blue = 1 in linear RGB.
// Preserving opacity and the background therefore preserves linear R+B,
// up to the RGBA16F blend and final sRGB quantisation.
function verifyBlends(scene, read) {
  const off=read('off'), red=read('red');
  const linear=Array.from({length:256},(_,i)=>i<=10?i/3294.6:((i/255+0.055)/1.055)**2.4);
  const sum=(img,i)=>linear[img[i]]+linear[img[i+2]];
  const methods=['over','winner','weighted'];
  const pairs=methods.map(rule=>read('cyan-'+rule));
  let maxEnergyError=0, changes=[0,0], maxStep=[0,0,0];
  for(const [k,rule] of methods.entries()){
    const cyan=pairs[k], blue=read('blue-'+rule);
    for(let i=0;i<off.length;i+=4){
      if(cyan[i]!==blue[i] || cyan[i+2]!==blue[i+2] || cyan[i+3]!==blue[i+3] || cyan[i+1]<blue[i+1])
        throw Error(scene+' palette mismatch '+rule+' '+i/4);
      if(k && cyan.readUInt32LE(i)!==pairs[0].readUInt32LE(i))changes[k-1]++;
      maxEnergyError=Math.max(maxEnergyError,Math.abs(sum(cyan,i)-sum(pairs[0],i)));
    }
  }
  const panda=read('cyan');
  const clear=off.readUInt32LE(0);
  const overlap=i=>off.readUInt32LE(i)===clear && red[i]>90 && panda[i+2]>90;
  // Compare neighbouring pixels away from character edges where both
  // isolated glows are visible. A larger step is a sharper colour change.
  let edges=0;
  for(let i=0;i<off.length;i+=4){
    if(!overlap(i))continue;
    for(const j of [i+4,i+3200]){
      if(j>=off.length || (j===i+4&&j%3200===0) || !overlap(j))continue;
      edges++;
      for(const [k,img] of pairs.entries()){
        maxStep[k]=Math.max(maxStep[k],Math.abs(img[i]-img[j]),Math.abs(img[i+2]-img[j+2]));
      }
    }
  }
  if(maxEnergyError>0.015)throw Error(scene+' unexpected R+B drift '+maxEnergyError);
  const result={scene,changes,edges,maxStep,maxEnergyError:+maxEnergyError.toFixed(5)};
  if(scene.endsWith('cross-1')){
    let delta=0;
    for(const colour of ['cyan','blue']){
      const tie=read(colour+'-tie');
      for(const sign of ['minus','plus']){
        const perturbed=read(colour+'-'+sign);
        for(let i=0;i<tie.length;i++)delta=Math.max(delta,Math.abs(tie[i]-perturbed[i]));
      }
      const start=(384*800+394)*4;
      result[colour]=methods.map(rule=>read(colour+'-'+rule).toString('hex',start,start+3));
    }
    result.delta=delta;
    if(delta>1)throw Error(scene+' jump near equal depth '+delta);
  }
  console.log(JSON.stringify(result));
}

// Measure the visible rear-colour band along the Level hand contact.
// Red and blue identify the two owners in these fixtures only.
const footprintRules=['weighted','mask','combined','wide','wide-combined'];
function verifyFootprint(scene,read){
  const off=read('off'), red=read('red'), cyan=read('cyan');
  const results={scene}, reference=read('cyan-weighted');
  for(const rule of footprintRules){
    const a=read('cyan-'+rule), b=read('blue-'+rule);
    let changed=0, reversals=0, maxStep=0;
    for(let i=0;i<a.length;i+=4){
      if(a[i]!==b[i] || a[i+2]!==b[i+2] || a[i+3]!==b[i+3] || a[i+1]<b[i+1])
        throw Error(scene+' palette mismatch '+rule+' '+i/4);
      if(a.readUInt32LE(i)!==reference.readUInt32LE(i))changed++;
      if(red[i]<=90||cyan[i+2]<=90||off.readUInt32LE(i)!==off.readUInt32LE(0))continue;
      for(const j of [i+4,i+3200]){
        if(j>=a.length || (j===i+4&&j%3200===0) || red[j]<=90 || cyan[j+2]<=90 || off.readUInt32LE(j)!==off.readUInt32LE(0))continue;
        maxStep=Math.max(maxStep,Math.abs(a[i]-a[j]),Math.abs(a[i+2]-a[j+2]));
      }
    }
    if(rule!=='weighted'&&!changed)throw Error(scene+' inactive '+rule);
    if(scene.endsWith('-level')){
      // Count rows that turn red to cyan and back, ignoring differences
      // of eight sRGB levels or less. Keep the crop fixed across methods.
      for(let y=250;y<=274;y++){
        let row='';
        for(let x=401;x<=422;x++){
          const i=(y*800+x)*4, delta=a[i]-a[i+2];
          row+=delta>8?'R':delta< -8?'C':'.';
        }
        if(/R.*C.*R/.test(row))reversals++;
      }
    }
    results[rule]={changed,maxStep,...(scene.endsWith('-level')?{reversals}:{})};
  }
  if(scene.endsWith('cross-1')){
    let delta=0;
    for(const rule of ['combined','wide-combined'])for(const colour of ['cyan','blue']){
      const tie=read(colour+'-'+rule+'-tie');
      for(const sign of ['minus','plus']){
        const test=read(colour+'-'+rule+'-'+sign);
        for(let i=0;i<tie.length;i++)delta=Math.max(delta,Math.abs(test[i]-tie[i]));
      }
    }
    results.tieDelta=delta;
    if(delta>2)throw Error(scene+' discontinuity '+delta);
  }
  console.log(JSON.stringify(results));
}

// Stage 3C.4 keeps the original frozen red/cyan shots with their own
// hashes. All other frames come from this run, including the removals.
function reviewOcclusion(api,graphics,folder) {
  if(!process.argv[5])throw Error('Supply the Stage 3C capture root');
  const original=path.join(process.argv[5],api+'-'+graphics,'images');
  for(const scene of ['cross-0','cross-1','cross-2','wall-0','wall-1','wall-2','panda','level','edge']){
    const read=state=>{
      const name=scene+'-'+state;
      const file=path.join(folder,name+'.rgba');
      const bytes=fs.readFileSync(file);
      add(api,graphics,name,file,bytes);
      return bytes;
    };
    const off=read('off');
    if(!off.equals(read('restored')))throw Error(scene+' failed removal');
    const red=read('red');
    if(scene.startsWith('cross-')){
      const old=fs.readFileSync(path.join(original,scene+'.rgba'));
      add(api,graphics,scene+'-original',original,old);
    }
    const cyan=read('cyan'),blue=read('blue');
    const wall=scene.startsWith('wall-');
    for(const rule of ['over','weighted','wide-combined']){
      const rc=read('cyan-'+rule),rb=read('blue-'+rule);
      let green=0, changes=0, left=0, right=0;
      for(let i=0;i<off.length;i+=4){
        if(rc[i]!==rb[i] || rc[i+2]!==rb[i+2] || rc[i+3]!==rb[i+3] || rc[i+1]<rb[i+1])
          throw Error(scene+' unexpected palette change at '+i/4);
        const base=off.readUInt32LE(i);
        if(wall&&base===0xff00ff00){
          green++;
          for(const frame of [red,cyan,blue,rc,rb]){
            if(frame.readUInt32LE(i)!==base)throw Error(scene+' tinted wall at '+i/4);
          }
        }
        if(rc.readUInt32LE(i)!==base){
          changes++;
          if(i%3200===0)left++;
          if(i%3200===3196)right++;
        }
      }
      if(!changes || (wall&&!green) || (scene==='edge'&&(!left||right)))throw Error(scene+' invalid coverage');
      if(rule==='wide-combined')console.log(api,graphics,scene,{green,changes,left,right});
    }
  }
}

for (const api of ['vulkan','dx12']) {
  for (const graphics of ['high','ultra']) {
    const folder = path.join(root, api+'-'+graphics, 'images');
    if(fade){
      console.log(api,graphics,'pose,palette,opacity,foreground_pixels,foreground_ratio,covered_pixels,transmission,max_linear_error');
      require('./plan_00046_fade.cjs')(folder,(name,file,bytes)=>{
        add(api,graphics,name,file,bytes);
        if(prior){
          const key=[api,graphics,name].join('-');
          if(!prior[key])throw Error('Missing comparison '+key);
          if(!require('node:zlib').gunzipSync(Buffer.from(prior[key],'base64')).equals(bytes))
            frames['old-'+key]=prior[key];
        }
      });
      for(const control of ['return-0','return-3','return-6','ordinary-0','ordinary-3','ordinary-6',
        'solo-off','solo-half','solo-full','solo-standard','wall-off','wall-on'])
        add(api,graphics,control,path.join(folder,control+'.rgba'));
      continue;
    }
    if(review){
      reviewOcclusion(api,graphics,folder);
      continue;
    }
    if(blend){
      for(const scene of ['cross-0','cross-1','cross-2','panda','level','near','far']){
        const images=new Map();
        const read=state=>{
          if(!images.has(state)){
            const name=scene+'-'+state;
            const file=path.join(folder,name+'.rgba');
            images.set(state,fs.readFileSync(file));
            add(api,graphics,name,file,images.get(state));
          }
          return images.get(state);
        };
        const verify=footprint?verifyFootprint:verifyBlends;
        verify(api+'-'+graphics+'-'+scene,read);
        for(const colour of ['cyan','blue']){
          read(colour);
          if(scene!=='cross-1'&&scene!=='panda')continue;
          for(const rule of footprint?footprintRules:['over','winner','weighted']){
            const state=colour+'-'+rule;
            if(!read(state).equals(read(state+'-reverse')))throw Error(scene+' insertion order');
          }
        }
      }
      continue;
    }
    if(palette){
      for(let step=0;step<3;step++){
        const scene='cross-'+step;
        const images={};
        for(const state of ['off','red','cyan','blue','red-cyan','red-blue']){
          const name=scene+'-'+state;
          const file=path.join(folder,name+'.rgba');
          images[state]=fs.readFileSync(file);
          add(api,graphics,name,file,images[state]);
        }
        verifyPalette(api+'-'+graphics+'-'+scene,images);
      }
      continue;
    }
    if(depth){
      for(let step=0;step<3;step++){
        const names=['cross-'+step,'wall-'+step+'-off','wall-'+step+'-both'];
        const [clear,off,both]=names.map(name=>{
          const file=path.join(folder,name+'.rgba');
          const pixels=fs.readFileSync(file);
          add(api,graphics,name,file,pixels);
          return pixels;
        });
        let wall=0, visible=0;
        for(let i=0;i<off.length;i+=4){
          if(off[i]===0 && off[i+1]===255 && off[i+2]===0){
            wall++;
            if(off.readUInt32LE(i)!==both.readUInt32LE(i))throw Error('Glow on solid wall at '+i/4);
          }
          if(off.readUInt32LE(i)!==both.readUInt32LE(i))visible++;
        }
        if(!wall||!visible||clear.equals(both))throw Error('Missing wall or glow');
        if(previous){
          const dir=path.join(previous,api+'-'+graphics,'images');
          const file=path.join(dir,names[0]+'.rgba');
          if(!off.equals(fs.readFileSync(path.join(dir,names[1]+'.rgba'))))throw Error('Standard changed');
          const old=fs.readFileSync(file);
          if(old.equals(clear))throw Error('Missing overlap change');
          add(api,graphics,'previous-'+step,file,old);
        }
        console.log({api,graphics,step,wall,visible});
      }
      continue;
    }
    if(pair){
      for(const scene of ['cowboy','panda','apart','edge']){
        const shots={};
        for(const state of ['off','red','cyan','both']){
          const name=scene+'-'+state;
          const file=path.join(folder,name+'.rgba');
          shots[state]=fs.readFileSync(file);
          add(api,graphics,name,file,shots[state]);
        }
        verifyPair(scene,shots);
      }
      continue;
    }
    for (const scene of ['cowboy','panda','front','rear','pair','grid','others']) {
      for (const bg of ['dark','light']) {
        const base = scene+'-'+bg;
        if (kernels) {
          if (['front','rear','others'].includes(scene)) continue;
          const results = new Set();
          for (const taps of [5,7,9]) {
            const dir = path.join(root, [api,graphics,taps].join('-'), 'images');
            const without = fs.readFileSync(path.join(dir,base+'.rgba'));
            const hash = createHash('sha256').update(without).digest('hex');
            if (!baseline.includes([api,graphics,base,800,600,hash].join(','))) {
              throw Error('Standard mismatch '+dir+' '+base);
            }
            if (taps === 5) add(api,graphics,base,path.join(dir,base+'.rgba'));
            results.add(add(api,graphics,base+'-'+taps,path.join(dir,base+'-blur.rgba')));
          }
          if (results.size !== 3) throw Error('Missing blur difference '+folder+' '+base);
          continue;
        }
        const names = gpu && scene !== 'others' ? [base, base+'-raw', base+'-blur'] : [base];
        for (const name of names) {
          add(api,graphics,name,path.join(folder,name+'.rgba'));
        }
      }
    }
  }
}
const template = gpu ? 'plan_00046_selection.html' : 'plan_00046_review.html';
const html = fs.readFileSync(path.join(__dirname,template),'utf8');
if (gpu && !kernels && !pair && !depth && !palette && !blend && !fade) {
  for (const row of baseline) {
    if (!manifest.includes(row)) throw Error('Standard mismatch '+row);
  }
}
fs.mkdirSync(out, {recursive:true});
fs.writeFileSync(path.join(out,'index.html'),html.replace('/*FRAMES*/{}', JSON.stringify(frames)),{flag:'wx'});
fs.writeFileSync(path.join(out,'hashes.csv'),manifest.join('\n')+'\n',{flag:'wx'});
