// Build the offline Plan 46 reviewer from the supervised framebuffer dumps.
// node .agent/plans/ref/plan_00046_review.cjs target/gpu-benchmark/46a renders/outline-46
const fs = require('node:fs');
const path = require('node:path');
const {createHash} = require('node:crypto');
const {gzipSync} = require('node:zlib');
const [root, out, mode] = process.argv.slice(2);
const kernels = mode === '--blur';
const gpu = mode === '--selection' || kernels;
const frames = {}, manifest = ['backend,graphics,frame,width,height,rgba_sha256'];
const baseline = fs.readFileSync(path.join(__dirname,'plan_00046_hashes.csv'),'utf8').trim().split(/\r?\n/);
function add(api,graphics,name,file) {
  const rgba = fs.readFileSync(file);
  if (rgba.length !== 800*600*4) throw Error(file);
  const hash = createHash('sha256').update(rgba).digest('hex');
  manifest.push([api,graphics,name,800,600,hash].join(','));
  frames[[api,graphics,name].join('-')] = gzipSync(rgba,{level:9}).toString('base64');
  return hash;
}
for (const api of ['vulkan','dx12']) {
  for (const graphics of ['high','ultra']) {
    const folder = path.join(root, api+'-'+graphics, 'images');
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
if (gpu && !kernels) {
  for (const row of baseline) {
    if (!manifest.includes(row)) throw Error('Standard mismatch '+row);
  }
}
fs.mkdirSync(out, {recursive:true});
fs.writeFileSync(path.join(out,'index.html'),html.replace('/*FRAMES*/{}', JSON.stringify(frames)),{flag:'wx'});
fs.writeFileSync(path.join(out,'hashes.csv'),manifest.join('\n')+'\n',{flag:'wx'});
