"""Write a standalone frame explorer using the validated comparison rows."""
import csv
import json

HTML = """<!doctype html><html lang="en-GB"><meta charset="utf-8"><title>Voxel visibility · 7C.2</title>
<style>
body{background:#101921;color:#e8edf4;font:16px system-ui;max-width:1100px;margin:auto;padding:2rem}
p{max-width:76ch;line-height:1.5;color:#c4d3e1} small{color:#a8c1d5}h1{margin:.4em 0}
table{width:100%;font-size:.9rem;border-collapse:collapse;font-variant-numeric:tabular-nums}
td,th{border-bottom:1px solid #36404b;padding:.5rem;text-align:right}
td:first-child,th:first-child{text-align:left}tbody tr:hover, tr.selected{background:#233444}
button{cursor:pointer;background:none;padding:0;border:none;color:#77e3da;font:inherit}
tfoot{font-weight:bold}.bar{display:inline-block;background:#ffc46b;height:.6em}
#frames td:last-child{width:20%;text-align:left}
</style>
<small>ANIMATRWR  /  PLAN 18  /  7C.2a–b</small>
<h1>Compute visibility vs indexed billboards</h1>
<p>Each row compares the same four MSAA samples before resolve. The control uses two overlapping characters. Choose a view to inspect individual frames. Both runs produced the same counts.</p>
<table><thead><tr><th>View</th><th>Frames</th><th>Occupied</th><th>Different IDs</th><th>Coverage</th><th>Order</th><th>Silhouette</th><th>Lost voxels</th><th>Extra voxels</th></tr></thead>
<tbody id="overview"></tbody><tfoot id="all"></tfoot></table>
<p><b>Coverage</b> means one winning layer failed the other path’s coverage test. <b>Order</b> means both covered the sample and selected different winners. <b>Silhouette</b> counts coverage changes against background. Lost and extra voxels count each point once per frame across both layers.</p>
<h2 id="caption"></h2><table><thead><tr><th>Frame</th><th>Occupied</th><th>Different IDs</th><th>Coverage</th><th>Order</th><th>Silhouette</th><th>Lost voxels</th><th>Extra voxels</th><th>ID changes</th></tr></thead><tbody id="frames"></tbody></table>
<p>Occupied includes any sample with a winner in either path. Bar lengths scale to the largest difference within the selected view. This is a correctness experiment with no timing data.</p><script>
const data=DATA, el=id=>document.getElementById(id)
function cells(rows){return ['union','diff','edges','ordering','silhouette','missing','extra'].map(k=>'<td>'+rows.reduce((n,r)=>n+r[k],0).toLocaleString('en-GB')+'</td>').join('')}
function show(btn,label,rows){
 document.querySelectorAll('tr.selected').forEach(r=>r.classList.remove('selected'))
 btn.closest('tr').classList.add('selected')
 el('caption').textContent=label
 const max=Math.max(1,...rows.map(r=>r.diff))
 el('frames').innerHTML=rows.map(r=>'<tr><td>'+r.frame+'</td>'+cells([r])+'<td><span class="bar" style="width:'+100*r.diff/max+'%"></span></td></tr>').join('')
}
for(const k of new Set(data.map(r=>r.case))){
 const rows=data.filter(r=>r.case==k),label=k.split('-')[0]+' · '+(k.endsWith('small')?'800 × 600':'1920 × 1080')
 const tr=el('overview').insertRow()
 tr.innerHTML='<td><button>'+label+'</button></td><td>'+rows.length+'</td>'+cells(rows)
 const b=tr.querySelector('button')
 b.onclick=()=>show(b,label,rows)
 if(k=='full-small')b.click()
}
el('all').innerHTML='<tr><td>All scenes</td><td>'+data.length+'</td>'+cells(data)+'</tr>'
</script></html>"""


def write_report(folder, rows):
    with (folder / "comparison.csv").open("w", newline="", encoding="utf-8") as stream:
        writer = csv.DictWriter(stream, fieldnames=rows[0].keys())
        writer.writeheader()
        writer.writerows(rows)
    data = json.dumps(rows).replace("<", "\\u003c")
    (folder / "index.html").write_text(HTML.replace("=DATA,", "=" + data + ","), encoding="utf-8")
