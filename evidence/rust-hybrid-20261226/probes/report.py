"""Build the Chinese report from verified measurements, no hard-coded results."""
import json
from pathlib import Path
import sys

out=Path(sys.argv[1]).resolve()
data=json.loads((out/"summary.json").read_text(encoding="utf8"))
c=data["common"]
h=data["helper"]
m=data["machine"]
r=data["checks"]
modes={"original":"原版 WebView2","cpu":"第 35 轮 CPU","gpu":"第 35 轮 GPU","hybrid":"混合版默认主岛"}
targets={"gpu":"GPUI Kit","cpu":"Win32 兼容版"}
common={"idle":"空闲","openClose":"展开收起","countdown":"紧凑倒计时"}
states={"resident":"仅主岛","questionIdle":"仅问答空闲","stream":"流式输出","reportsIdle":"仅检索空闲",
    "bothIdle":"双窗口空闲","scrollBoth":"双窗口，检索滚动","warmWithoutWindows":"无窗口保温","afterExit":"助手退出后"}
phases={"cold":"冷启动","warm":"保温重开","sibling":"第二窗口","reuse":"复用现有窗口"}
lines=[]
def line(s=""):
    lines.append(s)
def row(*cells):
    line("| "+" | ".join(map(str,cells))+" |")
def table(*headers):
    row(*headers)
    row(*["---"]*len(headers))
def value(key,phase,metric):
    return c[key]["phases"][phase][metric]["median"]
def change(a,b):
    return "无法计算" if not b else f"{100*(a/b-1):+.1f}%"
line("# Windows 性能对照")
line()
line("[交互图表](comparison.html) · [结构化汇总](summary.json) · [实机验收](../README.md)")
line()
line(f"本次使用 Windows 11 {m['windows']}，{m['display'][0]} × {m['display'][1]}，{m['dpi']} DPI，{m['physical']} 个物理核心、{m['logical']} 个逻辑处理器。原版使用 WebView2 {m['webview']}。主岛与助手均来自同一份未签名发行包。")
line()
line("## 常驻开销")
line()
line(f"无业务窗口时，混合版主岛的私有提交中位数为 **{value('hybrid','idle','private'):.2f} MiB**，相对第 35 轮 CPU 为 {change(value('hybrid','idle','private'),value('cpu','idle','private'))}，相对第 35 轮 GPU 为 {change(value('hybrid','idle','private'),value('gpu','idle','private'))}。三个原生配置都单独核验实际后端，混合版没有创建助手进程。")
line()
table("场景","模式","整机 CPU %","私有提交 MiB","工作集 MiB","最忙 GPU 引擎 %","共享显存 MiB","最多进程")
for key,label in common.items():
    for mode,name in modes.items():
        v=c[mode]["phases"][key]
        def f(k,n=2):
            return f'{v[k]["median"]:.{n}f}'
        row(label,name,f("cpuMachine",3),f("private"),f("ws"),f("gpu",3),f("shared"),v["processes"]["max"])
line()
line("四版各启动四次，空闲 6 秒，展开和收起各三次共 8.1 秒，倒计时 6 秒。资源数据按各次测量整段聚合后取四次中位数。原版统计完整 WebView2 子树，工作台及合成服务单列在应用树之外。共享工作集可能跨进程重复，不能与私有提交或显存相加。整机 CPU 以全部逻辑处理器为分母。最忙 GPU 引擎按实际采样间隔加权，零值也可能表示当前进程没有匹配的活跃引擎。")
line()
line("## 主岛可见变化")
line()
table("模式","启动中位 ms","首个区域变化中位 ms","首个屏幕变化中位 ms","500 ms 内变化数中位","可见变化间隔 P95 ms","合并更新","进程树变化时段")
for key,label in modes.items():
    item=c[key]
    row(label,*(f'{item[v]["median"]:.2f}' for v in ["bootMs","firstRegionMs","firstVisibleMs","changes"]),
        f'{item["intervalsMs"]["p95"]:.2f}',item["merged"],item["churn"])
line()
line("启动计到首次可见且输入区域有效的空岛。启动后四轮测量复用系统文件缓存。窗口区域和 DXGI 桌面观察在独立操作时段进行，画面变化取开合前 500 毫秒的观测。独立采样器使用高于正常的调度优先级，被测程序仍用默认优先级。合并更新、遮挡和调度会影响数值，观察结果不能证明每一次 DWM 提交均已呈现。")
line()
line("## 从全局快捷键到可输入")
line()
line("按真实全局快捷键打开工具，先确认应用进程、前台窗口和输入焦点，再提交一个合成中文字符。下表计到输入框实际接收字符，包含发送和观测延迟。使用 Unicode 键盘事件，不改剪贴板或输入法。没有把收到开窗请求视作就绪。")
line()
table("路径","状态","样本","问答中位 / P95 ms","检索中位 / P95 ms","合并中位 / P95 ms","合并最大 ms")
for mode,backend in targets.items():
    for key,label in phases.items():
        v=h[mode]["latency"][key]
        def pair(tool):
            x=v[tool]["committedMs"]
            return f'{x["median"]:.2f} / {x["p95"]:.2f}'
        row(backend,label,v["both"]["committedMs"]["n"],pair("ask"),pair("reports"),pair("both"),
            f'{v["both"]["committedMs"]["max"]:.2f}')
line()
line("冷启动时仅有主岛。保温重开时助手仍在，原来的业务窗口都已销毁。助手可以提前分配不含编辑器会话或报告内容的空白目标。第二窗口与第一扇窗口共用助手。复用现有窗口会保留原草稿。延迟测试将关窗保温临时设为 1,200 毫秒，以便反复测量。问答和检索交替先开。P95 用最近秩，单工具冷启动的 10 个样本中 P95 等于最大值。")
line()
for mode,label in targets.items():
    vals=h[mode]["latency"]["warm"]
    worst=max(vals[t]["committedMs"]["p95"] for t in ("ask","reports"))
    line(f"- {label} 的两项保温重开 P95 较高值为 {worst:.2f} ms，{'达到' if worst<100 else '未达到'}建议的 100 ms 以内目标。")
line()
line("## 业务窗口的资源与回收")
line()
table("路径","操作","进程","秒","整机 CPU %","私有提交 MiB","工作集 MiB","最忙 GPU 引擎 %","共享显存 MiB","GPU 提交 MiB")
for mode,backend in targets.items():
    for key,label in states.items():
        v=h[mode]["phases"][key]
        row(backend,label,v["processes"],f'{v["seconds"]:.2f}',f'{v["cpuMachine"]:.3f}',f'{v["private"]:.2f}',
            f'{v["ws"]:.2f}',f'{v["gpu"]:.3f}',f'{v["shared"]:.2f}',f'{v["gpuCommitted"]:.2f}')
line()
for mode,label in targets.items():
    v=h[mode]
    line(f"- {label} 关闭最后一扇业务窗口后，{v['retiredSeconds']:.2f} 秒观测到助手退出，剩余主岛私有提交均值为 {v['phases']['afterExit']['private']:.2f} MiB。")
line()
line(f"每条路径分别做一轮有限资源采样，使用默认 30 秒保温。业务窗口只比较同一混合版中的两种路径。问答用本地说明检索，不包含模型推理。输出阶段为固定 3.3 秒，可能包括输出结束后的尾段。滚动在 1,200 条本地样例上发送相同的 100 次滚轮输入，间隔 50 毫秒。GPUI Kit 首个可见行移动约 {h['gpu']['scrollRows']} 行，Win32 兼容版约 {h['cpu']['scrollRows']} 行，行距和原生控件的滚动步幅不同，不能据此推算单行渲染效率。")
line()
line("关窗保温阶段在关窗后 0.4 秒开始采样，包括运行时和可选空白窗口的资源。它不覆盖关窗后最初几百毫秒准备控件的瞬时 CPU 或 GPU 成本。保温阶段的低利用率不能解释成零成本。")
line()
line("## 取样边界与复核")
line()
line(f"共有对照共 {r['tests']} 次有效启动、{r['resourceWindows']} 段进程树采样、{r['resourceSamples']} 个样本、{r['hrgn']} 次区域观察、{r['desktop']} 次桌面观察。桌面输入或桌面状态变化排除了 {r['excluded']} 次尝试，保留尝试记录。测量全程低频监测到的整机 CPU 中位数为 {m['ambientCpu']['median']:.1f}%，P95 为 {m['ambientCpu']['p95']:.1f}%，可用内存最低 {m['availableMiB']['min']:.0f} MiB。该数据仅作环境背景，不据此挑选结果。")
line()
line("每个测试块按四种不同顺序执行，轮换每种模式所处的位置和相邻模式。整个进程树按 PID 和创建时间识别，CPU 用同一进程在采样段内的时差累计。进程中途加入、退出时，仅能覆盖其实际观测区间。每 250 毫秒采样，短时峰值可能遗漏。设备、驱动、系统缓存、应用焦点和后台负载都会影响结果。")
line()
for path in data["sourceSHA256"]:
    line("- ["+path+"](../"+path+")")
line()
line("[汇总脚本](../probes/analyze.py)从原始采样复算 CPU、工作集与私有提交，检查文件哈希、启动顺序、后端、观察器归属和样本覆盖。")
body="\n".join(lines)+"\n"
if data.get("cohorts"):
    body=body.replace("四版各启动四次","四版各启动八次").replace("取四次中位数","取八次中位数")
    body=body.replace("启动后四轮测量复用系统文件缓存","各次测量复用系统文件缓存")
    body=body.replace("单工具冷启动的 10 个样本中 P95 等于最大值","单工具冷启动共 20 次，P95 为第 19 个有序值")
    body=body.replace("每条路径分别做一轮有限资源采样","每条路径分别做两轮有限资源采样，表中列出两轮的均值")
    body=body.replace("## 常驻开销","## 两轮测量\n\n[第一轮](../performance37/README.md)与[第二轮](../performance37-repeat/README.md)使用同一主岛、助手和历史参考文件。第一轮共有动作在助手优化前测得，主岛与最终包逐字节相同，且整段没有启动助手。第一轮业务动作使用隔离目录中与最终包哈希相同的助手。第二轮在正式交付目录独立复测。所有分位数从原始样本合并计算，不取两轮 P95 的平均数。\n\n## 常驻开销")
with (out/"README.md").open("x",encoding="utf8") as f:
    f.write(body)
