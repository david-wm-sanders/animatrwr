// node .agent/plans/ref/plan_00046_range.cjs target/gpu-benchmark/46v renders/outline-46-range target/gpu-benchmark/46x
const fs = require('node:fs'), path = require('node:path');
const assert = require('node:assert/strict');
const {createHash} = require('node:crypto');
const {gzipSync} = require('node:zlib');
const [root, out, viewer] = process.argv.slice(2);
const read = file => fs.readFileSync(file, 'utf8');
const prior = new Map(read(path.join(__dirname, 'plan_00046_hashes.csv')).trim().split(/\r?\n/).slice(1).map(line => {
  const [api, profile, name, , , hash] = line.split(',');
  return [[api, profile, name].join('-'), hash];
}));
const frames = {}, keys = {}, centres = {}, blend = {};
const manifest = ['backend,graphics,frame,width,height,rgba_sha256'];
let pairs = 0;
for (const api of ['vulkan','dx12']) for (const profile of ['high','ultra']) {
  const run = api + '-' + profile;
  const folder = path.join(root, run);
  const report = JSON.parse(read(path.join(folder,'guard/result.json')));
  assert(report.recovered && !report.stop_reason && report.exit_code === 0 && report.backend === api);
  for (const [,zoom,weight] of read(path.join(folder,'guard/stderr.log')).matchAll(/zoom=(\d+) px_per_unit=\S+ near_fraction=(\S+)/g)) {
    blend[zoom] ??= +weight;
    assert.equal(blend[zoom], +weight);
  }
  for (const bg of ['dark','light']) for (const zoom of [1,2,3,4,6,8,12]) {
    assert(Number.isFinite(blend[zoom]));
    const key = [run,bg,zoom].join('-');
    let base, peerBase;
    for (const far of ['off',4,5,6]) {
      const name = [bg,zoom,far].join('-');
      const rgba = fs.readFileSync(path.join(folder,'images',name+'.rgba'));
      assert.equal(rgba.length, 800*600*4);
      const hash = createHash('sha256').update(rgba).digest('hex');
      manifest.push([api,profile,name,800,600,hash].join(','));
      frames[hash] ??= gzipSync(rgba,{level:6}).toString('base64');
      keys[key+'-'+far] = hash;
      if (api === 'dx12') {
        const peer = fs.readFileSync(path.join(root,'vulkan-'+profile,'images',name+'.rgba'));
        if (far === 'off') peerBase = peer;
        else for (let c=0;c<rgba.length;c++) {
          if (rgba[c]-base[c] !== peer[c]-peerBase[c]) throw Error(key+' glow differs at byte '+c);
        }
        if (rgba.equals(peer)) pairs++;
        else {
          let differences = 0;
          for (let i=0;i<rgba.length;i+=4) if (rgba.readUInt32LE(i) !== peer.readUInt32LE(i)) differences++;
          console.log(key,far,differences,'different pixels');
        }
      }
      if (viewer && zoom===1 && (far==='off'||far===5)) {
        const images = path.join(viewer,run,'images');
        const live = fs.readFileSync(path.join(images,bg+(far===5?'-cyan':'-off')+'.rgba'));
        assert(live.equals(rgba),run+' '+name+' viewer did not match the reference');
        if(far===5){
          const dark = fs.readFileSync(path.join(images,bg+'-contrast.rgba'));
          assert.equal(dark.length,rgba.length);
          assert(!dark.equals(rgba) && !dark.equals(base));
          const digest = createHash('sha256').update(dark).digest('hex');
          manifest.push([api,profile,bg+'-contrast',800,600,digest].join(','));
          frames[digest] ??= gzipSync(dark).toString('base64');
          keys[key+'-contrast'] = digest;
          if(api==='dx12')assert.equal(digest,keys['vulkan-'+profile+'-'+bg+'-1-contrast']);
        }
      }
      if (far === 'off') {
        if (zoom === 1) assert.equal(hash, prior.get(run+'-grid-'+bg));
        base = rgba;
        continue;
      }
      let x0=800,y0=600,x1=0,y1=0,changed=0,backdrop=0,visible=0;
      for (let i=0;i<rgba.length;i+=4) {
        if (rgba.readUInt32LE(i) === base.readUInt32LE(i)) continue;
        const x = (i/4)%800, y = Math.floor(i/3200);
        x0=Math.min(x0,x); x1=Math.max(x1,x); y0=Math.min(y0,y); y1=Math.max(y1,y);
        changed++;
        if (base.readUInt32LE(i) === base.readUInt32LE(0)) backdrop++;
        // Approximate encoded monochrome contrast, for comparing the same scene only.
        const delta = [0.2126,0.7152,0.0722].reduce((sum,w,c)=>sum+w*(rgba[i+c]-base[i+c]),0);
        if (Math.abs(delta)>=10) visible++;
      }
      assert(changed > 0);
      if (far===6) centres[key]=[Math.round((x0+x1)/2),Math.round((y0+y1)/2)];
      if (zoom===1) console.log(run,bg,far,{changed,backdrop,visible});
    }
  }
}
console.log('Matched backend pairs',pairs,'of 112. Unique frames',Object.keys(frames).length);
fs.mkdirSync(out,{recursive:true});
fs.writeFileSync(path.join(out,'hashes.csv'),manifest.join('\n')+'\n');
const html = read(path.join(__dirname,'plan_00046_range.html'));
fs.writeFileSync(path.join(out,'index.html'),html.replace('/*DATA*/',JSON.stringify({frames,keys,centres,blend})));
