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
const gpu = mode === '--selection' || kernels || pair || depth || palette;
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

for (const api of ['vulkan','dx12']) {
  for (const graphics of ['high','ultra']) {
    const folder = path.join(root, api+'-'+graphics, 'images');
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
if (gpu && !kernels && !pair && !depth && !palette) {
  for (const row of baseline) {
    if (!manifest.includes(row)) throw Error('Standard mismatch '+row);
  }
}
fs.mkdirSync(out, {recursive:true});
fs.writeFileSync(path.join(out,'index.html'),html.replace('/*FRAMES*/{}', JSON.stringify(frames)),{flag:'wx'});
fs.writeFileSync(path.join(out,'hashes.csv'),manifest.join('\n')+'\n',{flag:'wx'});
