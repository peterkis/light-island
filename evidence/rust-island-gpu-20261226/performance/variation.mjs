// Descriptive analysis only. Groups are the six predeclared launch-order blocks.
import {readFileSync,writeFileSync} from 'node:fs';
import {resolve,join} from 'node:path';
import {createHash} from 'node:crypto';
import assert from 'node:assert/strict';
const root=resolve(process.argv[2]);
const raw=readFileSync(join(root,'results.json'));
const data=JSON.parse(readFileSync(join(root,'summary.json')));
const coverage=JSON.parse(readFileSync(join(root,'coverage.json')));
const digest=createHash('sha256').update(raw).digest('hex');
assert.equal(coverage.dataSha256,digest);
assert.equal(data.sourceHash,digest);
assert.equal(data.status,'MEASURED');
assert.equal(coverage.status,'PASS');
assert.equal(data.trials.length,18);
const clients=['original','cpu','gpu'];
const sections={idle:'空闲',openClose:'连续开合',countdown:'倒计时'};
const measures={cpuMsPerSecond:'CPU 时间 ms/s',privateMiB:'私有提交 MiB',workingSetMiB:'工作集 MiB'};
const blocks=Array.from({length:6},(_,i)=>Object.fromEntries(data.trials.slice(i*3,i*3+3).map(t=>[t.client,t])));
for(const b of blocks)assert.deepEqual(Object.keys(b).sort(),[...clients].sort());
function distribution(values){
  const v=values.slice().sort((a,b)=>a-b);
  assert.ok(v.every(Number.isFinite));
  return {min:v[0],max:v.at(-1),median:(v[Math.floor((v.length-1)/2)]+v[Math.floor(v.length/2)])/2,values};
}
const report=['# 三版性能的逐组波动','',
  '把连续三次启动作为一组，每组包含三种模式各一次，六组覆盖六种顺序。下表为六次的中位数及最小到最大值。右侧为同组数值较小、相等、较大的组数。相等按汇总保存的五位小数比较。只描述这台设备在本轮的波动，不能由六组数据推断其他硬件上的胜率。','',
  '| 场景 | 指标 | WebView2 | Rust CPU | Rust GPUI | CPU 对原版 | GPUI 对原版 | GPUI 对 CPU |',
  '| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |'];
const metrics=[];
function describe(scope,name,fn){
  const groups=Object.fromEntries(clients.map(c=>[c,distribution(blocks.map(b=>fn(b[c])))]));
  const labels=clients.map(c=>{
    const x=groups[c];
    return x.median.toFixed(2)+' （'+x.min.toFixed(2)+'–'+x.max.toFixed(2)+'）';
  });
  const vs=[['cpu','original'],['gpu','original'],['gpu','cpu']].map(([left,right])=>{
    const delta=blocks.map(b=>+(fn(b[left])-fn(b[right])).toFixed(5));
    return {left,right,smaller:delta.filter(d=>d<0).length,equal:delta.filter(d=>d===0).length,
      greater:delta.filter(d=>d>0).length,differences:distribution(delta)};
  });
  metrics.push({scope,name,groups,vs});
  report.push('| '+[scope,name,...labels,...vs.map(p=>[p.smaller,p.equal,p.greater].join(' / '))].join(' | ')+' |');
}
describe('启动','首个可见区域 ms',t=>t.firstRegionMs);
for (const [k,scope] of Object.entries(sections)) {
  for(const [m,name] of Object.entries(measures))describe(scope,name,t=>t.phases[k].tree[m]);
  describe(scope,'最忙 GPU 引擎 %',t=>t.phases[k].gpu.busiestEnginePct);
}
for (const d of ['open','close']){
  describe(d==='open'?'展开':'收起','桌面首动 ms',t=>distribution(t.desktop[d].latencyMs).median);
  describe(d==='open'?'展开':'收起','桌面间隔 P95 ms',t=>{
    const times=[...t.desktop[d].intervalMs].sort((a,b)=>a-b);
    return times[Math.ceil(times.length*.95)-1];
  });
}
report.push('',
  '桌面观测时先在每次启动内合并同方向的两条轨迹，再统计这六次启动的分布。因分组不同，其数值可以与[主报告](BENCHMARK.md)中按全部首动或全部间隔汇总的结果不同。CPU 时间粒度有限，短窗口中的 0 不代表完全不消耗资源。','',
  '共采集 '+coverage.resourceWindows+' 段、'+coverage.resourceSamples+' 个进程树快照，每段 '+coverage.countRange.join('–')+' 个，最长间隔 '+coverage.maxGapMs+' 毫秒。桌面采集 '+coverage.dxgi+' 段，窗口区域采集 '+coverage.hrgn+' 段。全部硬件轮次共提交 '+coverage.counters.presented+' 帧，其中 GPUI 主体 '+coverage.counters.body+' 帧，滤镜 '+coverage.counters.filters+' 帧。应用提交数与显示器上可见的帧数分别统计。','',
  '[原始试验](results.json) · [启动顺序](selection.json) · [采样覆盖](coverage.json) · [按组差值](dispersion.json)','');
writeFileSync(join(root,'dispersion.json'),JSON.stringify({dataSha256:digest,metrics},null,2)+'\n',{flag:'wx'});
writeFileSync(join(root,'VARIATION.md'),report.join('\n'),{flag:'wx'});
console.log(report.join('\n'));
