// Standalone copy for delivery. The two measured cohorts and raw files
// are immutable. On narrow screens expose every metric with its own label.
import {mkdirSync, readFileSync, writeFileSync,copyFileSync,constants} from 'node:fs';
import {fileURLToPath} from 'node:url';
import {join} from 'node:path';
import assert from 'node:assert/strict';
const path=fileURLToPath(new URL('../performance/',import.meta.url));
const folder=join(path,'portable');
mkdirSync(folder);
copyFileSync(join(path,'summary.json'),join(folder,'summary.json'),constants.COPYFILE_EXCL);
const raw=readFileSync(join(path,'comparison.html'),'utf8');
const style=`
@media(max-width:720px){
 .table{overflow:visible}
 .table table,.table tbody{display:block;width:100%}
 .table thead{position:absolute;clip-path:inset(50%);width:1px;height:1px;overflow:hidden}
 .table tr{display:grid;grid-template-columns:repeat(3,minmax(0,1fr));gap:10px 8px;
           padding:14px 0;border-bottom:1px solid var(--line);white-space:normal}
 .table td{padding:0;text-align:left;font-size:14px;border:0}
 .table td:first-child{grid-column:1/-1;font-size:14px;font-weight:650}
 .table td:not(:first-child):before{content:attr(data-label);display:block;line-height:1.35;
                   color:#596f78;font-size:11px;font-weight:400;margin-bottom:4px}
 .table .focus td:first-child{color:var(--accent)}
 .table .focus{background:#ebf7f4;padding:12px;border-radius:8px}
 .graph{margin:12px 0}.line{font-size:13px}
 header{font-size:12px;flex-wrap:wrap}.value{white-space:nowrap}
}
@media(max-width:380px){
 .table tr{grid-template-columns:repeat(2,minmax(0,1fr))}
 .line{grid-template-columns:100px minmax(0,1fr) 68px;font-size:11px}
}
`;
const rows=`
 const titles=Array.from($(id).querySelectorAll('th'),cell=>cell.textContent);
 for(const cell of $(id).querySelectorAll('td'))cell.dataset.label=titles[cell.cellIndex];
`;
const formatted=raw.replace('</style>',style+'</style>').replace("+'</tbody></table>';","+'</tbody></table>';"+rows);
assert.ok(formatted.includes('cell.dataset.label=titles'));
writeFileSync(join(folder,'comparison.html'),formatted,{flag:'wx'});
