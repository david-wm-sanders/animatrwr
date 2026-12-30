// Build the offline Plan 46 reviewer from the supervised framebuffer dumps.
// node .agent/plans/ref/plan_00046_review.cjs target/gpu-benchmark/46a renders/outline-46
const fs = require('node:fs');
const path = require('node:path');
const {createHash} = require('node:crypto');
const {gzipSync} = require('node:zlib');
const [root, out, mode] = process.argv.slice(2);
const gpu = mode === '--selection';
const frames = {}, manifest = ['backend,graphics,frame,width,height,rgba_sha256'];
for (const api of ['vulkan','dx12']) {
  for (const graphics of ['high','ultra']) {
    const folder = path.join(root, api+'-'+graphics, 'images');
    for (const scene of ['cowboy','panda','front','rear','pair','grid','others']) {
      for (const bg of ['dark','light']) {
        const base = scene+'-'+bg;
        const names = gpu && scene !== 'others' ? [base, base+'-raw', base+'-blur'] : [base];
        for (const name of names) {
          const rgba = fs.readFileSync(path.join(folder, name+'.rgba'));
          if (rgba.length !== 800*600*4) throw Error(name);
          const hash = createHash('sha256').update(rgba).digest('hex');
          manifest.push([api,graphics,name,800,600,hash].join(','));
          frames[[api,graphics,name].join('-')] = gzipSync(rgba,{level:9}).toString('base64');
        }
      }
    }
  }
}
const template = gpu ? 'plan_00046_selection.html' : 'plan_00046_review.html';
const html = fs.readFileSync(path.join(__dirname,template),'utf8');
if (gpu) {
  const baseline = fs.readFileSync(path.join(__dirname,'plan_00046_hashes.csv'),'utf8').trim().split(/\r?\n/);
  for (const row of baseline) {
    if (!manifest.includes(row)) throw Error('Standard mismatch '+row);
  }
}
fs.mkdirSync(out, {recursive:true});
fs.writeFileSync(path.join(out,'index.html'),html.replace('/*FRAMES*/{}', JSON.stringify(frames)),{flag:'wx'});
fs.writeFileSync(path.join(out,'hashes.csv'),manifest.join('\n')+'\n',{flag:'wx'});
