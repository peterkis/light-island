// Summarize the validated six-launch medians without conflating the
// compositor's snapshots with window region changes.
import fs from 'node:fs';
import path from 'node:path';
import assert from 'node:assert/strict';
import crypto from 'node:crypto';
const base = path.resolve(process.argv[2]);
const data=JSON.parse(fs.readFileSync(path.join(base,'summary.json')));
const sample=fs.readFileSync(path.join(base,'results.json'));
assert.equal(crypto.createHash('sha256').update(sample).digest('hex'),data.sourceHash);
assert.equal(data.status,'MEASURED');
const modes=['original','cpu','gpu'],names=['原版 WebView2','Rust CPU','Rust GPUI'];
const cases={idle:'空闲',openClose:'连续开合',countdown:'倒计时'};
const rows=['# 三版 Windows 性能实测','',
  '本机同一合成来源与完整动效，三种模式的全部六种顺序各运行一次。原版统计整个应用进程树。两种 Rust 模式使用同一发行 EXE，强制后端，验证 GPUI 主体与滤镜计数。开始时间 '+data.started+'，结束时间 '+data.ended+'。',
  '',
  'Windows '+data.windows+'，'+data.display.join(' × ')+'，'+data.dpi+' DPI，'+data.physicalCPUs+' 个物理核心，'+data.logicalCPUs+' 个逻辑核心，WebView2 '+data.webViewRuntime+'。同一原生画布的屏幕矩形为 '+data.canvas.join('、')+'。屏幕取样在自有底板上进行，程序未保存桌面画面。',
  '',
  '## 资源','',
  '内存为每个采样时段的均值再取六轮中位数。CPU 占比以整机逻辑核心时间为分母。GPU 取每次采样中进程树最忙的 WDDM 引擎，按间隔加权。工作集有共享页重复计算的可能。显存、系统提交与工作集口径不同，不相加。','',
  '| 场景 | 模式 | CPU ms/s | CPU % | 私有提交 MiB | 工作集 MiB | GPU % | 共享显存 MiB | 专用显存 MiB | 图形提交 MiB | 进程变化轮次 |',
  '|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|'];
const row=vals=>rows.push('| '+vals.join(' | ')+' |');
const median=(m,d=2)=>m.median.toFixed(d);
for(const [k,title] of Object.entries(cases)){
 for(const [i,name] of modes.entries()){
  const p=data[name].phases[k],cpu=p.tree,gpu=p.gpu;
  row([title,names[i],median(cpu.cpuMsPerSecond),median(cpu.cpuMachinePct,3),median(cpu.privateMiB),
      median(cpu.workingSetMiB),median(gpu.busiestEnginePct,3),median(gpu.sharedMiB),median(gpu.dedicatedMiB),median(gpu.committedMiB),p.churn]);
 }
}
rows.push('','## 启动与桌面响应','',
  '首个区域记录从创建进程到可见 HWND 出现有效区域，不能说明内容已经完全就绪。每版每方向 12 次 DXGI 桌面观测与 18 次 HRGN 区域观测分开执行。间隔来自命令后前 500 毫秒内相邻的变化。P95 在该方向的间隔样本上计算。图像内容、窗口区域和硬件呈现分别报告。','',
  '| 模式 | 首个区域 ms | 方向 | 桌面首次变化 ms | 500 ms 变化次数 | 桌面间隔 P95 ms | 超过 25 ms 的间隔 | 合并更新 | 区域首次变化 ms | 区域间隔 P95 ms | 区域漏采 |',
  '|---|---:|---|---:|---:|---:|---:|---:|---:|---:|---:|');
for(const [i,name] of modes.entries()){
 for(const dir of ['open','close']){
   const p=data[name],d=p.desktop[dir],g=p.trace[dir];
   row([names[i],median(p.firstRegionMs),dir==='open'?'展开':'收起',median(d.latencyMs),median(d.first500msCount,1),
        d.intervalMs.p95.toFixed(2),d.over25ms+' / '+d.intervalMs.n,d.mergedUpdates,median(g.latencyMs),
        g.intervalMs.p95.toFixed(2),g.misses]);
 }
}
rows.push('','合并更新表明观察器可能未捕获到每次桌面更新。不能从这些数字反推应用丢帧数或全设备的固定帧率。没有把 DWM 或模拟源的整机开销算入应用进程树。本轮只测三版都有的空闲、计时器开合和倒计时，不给原版补造拖放动作。','',
  '## 输入凭据','',
  '- 原版 SHA-256　'+data.original.sha256,
  '- Rust 两种模式 SHA-256　'+data.cpu.sha256,
  '- 原始采样 SHA-256　'+data.sourceHash,'',
  '[交互图表](comparison.html) · [六轮汇总](summary.json) · [全部试验](results.json)','');
fs.writeFileSync(path.join(base,'BENCHMARK.md'),rows.join('\n'),{flag:'wx'});
console.log(rows.filter(l=>l.startsWith('| ')).join('\n'));
