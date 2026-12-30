// Build the offline Plan 46 reviewer from the supervised framebuffer dumps.
// node .agent/plans/ref/plan_00046_review.cjs target/gpu-benchmark/46a renders/outline-46
const fs = require('node:fs');
const path = require('node:path');
const {createHash} = require('node:crypto');
const {gzipSync} = require('node:zlib');
const [root, out] = process.argv.slice(2);
const frames = {}, manifest = ['backend,graphics,frame,width,height,rgba_sha256'];
for (const api of ['vulkan','dx12']) {
  for (const graphics of ['high','ultra']) {
    const folder = path.join(root, api+'-'+graphics, 'images');
    for (const scene of ['cowboy','panda','front','rear','pair','grid','others']) {
      for (const bg of ['dark','light']) {
        const name = scene+'-'+bg;
        const rgba = fs.readFileSync(path.join(folder, name+'.rgba'));
        if (rgba.length !== 800*600*4) throw Error(name);
        const hash = createHash('sha256').update(rgba).digest('hex');
        manifest.push([api,graphics,name,800,600,hash].join(','));
        frames[[api,graphics,name].join('-')] = gzipSync(rgba,{level:9}).toString('base64');
      }
    }
  }
}
const html = fs.readFileSync(path.join(__dirname,'plan_00046_review.html'),'utf8');
fs.mkdirSync(out, {recursive:true});
fs.writeFileSync(path.join(out,'index.html'),html.replace('/*FRAMES*/{}', JSON.stringify(frames)),{flag:'wx'});
fs.writeFileSync(path.join(out,'hashes.csv'),manifest.join('\n')+'\n',{flag:'wx'});
