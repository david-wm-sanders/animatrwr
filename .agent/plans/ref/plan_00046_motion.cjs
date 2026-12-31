// Build a portable review from full GPU captures. Keep a hash per observation
// while storing only one compressed copy of identical raw frames.
const fs = require('node:fs'), path = require('node:path');
const assert = require('node:assert/strict');
const {createHash} = require('node:crypto');
const {gzipSync} = require('node:zlib');
const [root, prior, out, verify] = process.argv.slice(2);
const pilot = !out;
const old = new Map(fs.readFileSync(prior,'utf8').trim().split(/\r?\n/).slice(1).map(line=>{
  const [api,profile,name,,,hash]=line.split(',');
  return [[api,profile,name].join('-'),hash];
}));
const manifest = ['backend,graphics,frame,width,height,rgba_sha256'];
const frames = {}, keys = {};
const methods = ['standard','ordinary','wide'];
const scenes = ['pulse','colour','cross','pan'];
let matched=0, pairs=0, same=0, pixels=0, maxDelta=0;
for (const run of pilot ? ['vulkan-high-pilot'] : ['vulkan-high','vulkan-ultra','dx12-high','dx12-ultra']) {
  const [api,profile] = run.split('-');
  const folder = path.join(root,run);
  const result=JSON.parse(fs.readFileSync(path.join(folder,'result.json')));
  assert(result.recovered && !result.stop_reason && result.exit_code===0 && result.backend===api);
  const hashes = {};
  for(const filename of fs.readdirSync(path.join(folder,'images')).sort()){
    if(!filename.endsWith('.rgba') || filename.startsWith('warm-'))continue;
    const name=filename.slice(0,-5);
    const rgba=fs.readFileSync(path.join(folder,'images',filename));
    assert.equal(rgba.length,800*600*4);
    const hash=createHash('sha256').update(rgba).digest('hex');
    manifest.push([api,profile,name,800,600,hash].join(','));
    hashes[name]=hash;
    keys[run+'-'+name]=hash;
    if(!pilot)frames[hash]??=gzipSync(rgba,{level:3}).toString('base64');
    if(api==='dx12'){
      pairs++;
      if(keys['vulkan-'+profile+'-'+name]===hash)same++;
      else {
        const other=fs.readFileSync(path.join(root,'vulkan-'+profile,'images',filename));
        for(let i=0;i<rgba.length;i+=4){
          if(rgba.readUInt32LE(i)===other.readUInt32LE(i))continue;
          pixels++;
          for(let c=i;c<i+4;c++)maxDelta=Math.max(maxDelta,Math.abs(rgba[c]-other[c]));
        }
      }
    }
  }
  const check=(name,ref=name)=>{
    const key=api+'-'+profile+'-'+ref;
    assert(old.has(key) && hashes[name],name);
    assert.equal(hashes[name],old.get(key),run+' '+name+' vs '+ref);
    matched++;
  };
  for(const name of ['off','red','pair-cyan'])check('approach-0-'+name);
  for(const [name,ref] of Object.entries({both:'pair-cyan',rear:'cyan',front:'red',off:'off',restored:'pair-cyan'}))
    check('event-'+name,'approach-0-'+ref);
  check('event-despawn','approach-6-cyan');
  check('event-clear','approach-6-off');
  // The rear-only comparison has no warm-up capture here. Reuse 3D.1's
  // verified digest. Identical frames share a single RGBA payload.
  keys[run+'-approach-0-cyan']=old.get(api+'-'+profile+'-approach-0-cyan');
  for(const s of ['colour','cross','pan']){
    check(s+'-wide-00','approach-0-pair-cyan');
    check(s+'-ordinary-00','ordinary-0');
  }
  const n=pilot?4:30;
  for(const scene of scenes){
    for(const method of methods){
      const names=Array.from({length:n+1},(_,i)=>scene+'-'+method+'-'+String(i).padStart(2,'0'));
      assert(names.every(name=>hashes[name]));
      if(method==='standard' && ['colour','pulse'].includes(scene)){
        for(const name of names)check(name,'approach-0-off');
      } else assert(new Set(names.map(name=>hashes[name])).size>1,scene+' '+method);
    }
  }
  console.log(run,Object.keys(hashes).length,'frames',result.peak_used_mib-result.idle_adapter.used,'MiB growth');
  if(!pilot)for(const method of ['ordinary','wide'])inspect(folder,method);
}
console.log(matched,'verified references, identical API pairs',same,'/',pairs,'differing pixels',pixels,'peak delta',maxDelta);
if(!pilot){
  const html=fs.readFileSync(path.join(__dirname,'plan_00046_motion.html'),'utf8');
  const page=html.replace('/*DATA*/',()=>JSON.stringify({frames,keys}));
  const csv=manifest.join('\n')+'\n';
  if(verify==='--verify'){
    assert(fs.readFileSync(path.join(out,'index.html'),'utf8')===page,'page mismatch');
    assert(fs.readFileSync(path.join(out,'hashes.csv'),'utf8')===csv,'manifest mismatch');
  }else{
    fs.mkdirSync(out);
    fs.writeFileSync(path.join(out,'index.html'),page);
    fs.writeFileSync(path.join(out,'hashes.csv'),csv);
  }
}

// Work in decoded sRGB levels for visible steps. Skip silhouette movement
// when the central sample or its four neighbours touch ink in either frame.
function inspect(folder,method){
  const read=(s,m,k)=>fs.readFileSync(path.join(folder,'images',s+'-'+m+'-'+String(k).padStart(2,'0')+'.rgba'));
  const plain=read('pan','standard',0);
  const bg=plain.readUInt32LE(0);
  let last,previous,prevPlain,peak=0,changed=0;
  const hist=new Float64Array(256);
  const pulse=[];
  for(let k=0;k<=30;k++){
    const a=read('pulse',method,k),b=read('colour',method,k);
    const pan=read('pan',method,k),base=read('pan','standard',k);
    let red=0;
    for(let i=4*801;i<base.length-4*801;i+=4){
      if(plain.readUInt32LE(i)===bg)red+=Math.max(0,a[i]-plain[i]);
      if(last){
        if(b[i]!==last[i] || b[i+2]!==last[i+2])changed++;
        peak=Math.max(peak,Math.abs(b[i+1]-last[i+1]));
      }
      if(!previous || base.readUInt32LE(i)!==bg || prevPlain.readUInt32LE(i)!==bg)continue;
      if(Math.max(pan[i],pan[i+2],previous[i],previous[i+2])<55)continue;
      if(![-3200,-4,4,3200].every(d=>base.readUInt32LE(i+d)===bg && prevPlain.readUInt32LE(i+d)===bg))continue;
      hist[Math.max(Math.abs(pan[i]-previous[i]),Math.abs(pan[i+1]-previous[i+1]),Math.abs(pan[i+2]-previous[i+2]))]++;
    }
    pulse.push(red);
    last=b;previous=pan;prevPlain=base;
  }
  const total=hist.reduce((a,b)=>a+b);
  const percentile=q=>{let sum=0;return hist.findIndex(v=>(sum+=v)>=q*total)};
  assert(total && pulse.at(-1)>pulse[0] && peak>0);
  console.log(method,'pulse decreases',pulse.filter((v,i)=>i && v<pulse[i-1]).length,
    'green peak step',peak,'red/blue changes',changed,'pan samples',total,'p95/p99/max',...[.95,.99,1].map(percentile),
    'above 40',hist.slice(41).reduce((a,b)=>a+b));
}
