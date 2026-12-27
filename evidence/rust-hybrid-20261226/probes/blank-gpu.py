"""A blank GPUI target is a newly allocated window without a Pane or editor."""
from variant import bind,d,sys,ev
from types import SimpleNamespace
C,W,u=d.C,d.W,d.USER
ENUM=d.native["ENUM"]
req=d.require
u.GetClassNameW.argtypes=[W.HWND,W.LPWSTR,C.c_int]
u.GetWindowTextLengthW.argtypes=[W.HWND]

def window_class(h):
    result=C.create_unicode_buffer(120)
    req(u.GetClassNameW(h,result,len(result)),"Missing native class")
    return result.value

def top_windows(pid,expected):
    found=[]
    @ENUM
    def visit(h,_):
        if d.owner(h)==pid and not u.GetWindow(h,4) and window_class(h)==expected:
            found.append(h)
        return True
    u.EnumWindows(visit,0)
    return set(found)

def test(p):
    p.launch("--business-idle-ms=3500")
    a=p.show(d.ASK)
    p.type(a,"拖动")
    p.key(a,13)
    p.expect(a,"Phase",3,10)
    p.type(a,"合成草稿")
    b=p.show(d.REPORTS)
    p.expect(b,"Rows",1200)
    p.type(b,"DEMO-1200")
    p.key(b,13)
    p.expect(b,"Items",4)
    pid=p.helper().pid
    kind=window_class(a)
    former={a,b}
    original={d.ASK:d.bounds(a),d.REPORTS:d.bounds(b)}
    before=top_windows(pid,kind)-former
    p.close(b)
    p.settle(.35)
    req(top_windows(pid,kind)-before=={a},"Unexpected allocation while another view is open")
    p.close(a)
    p.await_("ready target count",lambda:len(top_windows(pid,kind)-before)==2,2.4)
    p.settle(.3)
    empty=top_windows(pid,kind)-before
    req(not any(u.IsWindow(h) for h in former) and not former.intersection(empty),"Old view HWND survived")
    req(len(empty)==2,"Unexpected standby window count")
    for h in empty:
        req(d.owner(h)==pid and not u.IsWindowVisible(h) and u.GetWindowTextLengthW(h)==0,"Standby surface visible or titled")
        req(not any(d.diag(h,k) for k in ["Kind","Window","Focus","Input","Output","Hits","Rows","Items",
                                 "Loading","Selection","Expiry","Masked","MaskDue","Protected"]),"Surface has a session")
    p.passed("physical windows gone, new untitled invisible targets contain no editor or session markers",count=len(empty))
    for tool in [d.REPORTS,d.ASK]:
        h=p.show(tool)
        req(h in empty and d.diag(h,"Prepared")==1,"Unexpected blank target")
        empty.remove(h)
        req(d.bounds(h)==original[tool],"Reopen changed geometry")
        p.expect(h,"Input",0)
        if tool==d.REPORTS:
            p.expect(h,"Rows",1200)
            p.expect(h,"Items",0)
            p.expect(h,"Expiry",0)
            p.picture(h,"empty-reports")
            p.type(h,"血常规")
            p.key(h,13)
            p.expect(h,"Items",4)
            b=h
        else:
            p.expect(h,"Phase",1)
            p.expect(h,"Output",0)
            p.picture(h,"empty-ask")
            p.type(h,"快捷键")
            p.key(h,13)
            p.expect(h,"Phase",3)
            a=h
    req(not empty,"Standby view not replaced")
    p.passed("new focused views have original bounds, no old inputs, immediate interaction")
    p.close(a)
    p.close(b)
    p.retired()
    req(not top_windows(pid,kind),"Graphics window after retirement")
    p.stop("island")

if __name__=="__main__":
    tag,name=sys.argv[1:]
    if tag!="installed":bind(tag)
    path=(ev/name).resolve()
    req(path.parent==ev and not path.exists(),"Use fresh directory")
    path.mkdir()
    p=d.Probe(path,17330,SimpleNamespace(business_sha=d.sha(d.HOST),island_sha=d.sha(d.ISLAND),suite="gpu-empty"))
    try:
        p.setup()
        test(p)
        p.report["status"]="PASS"
    except Exception as err:
        p.report["failure"]=str(err)
        raise
    finally:
        p.teardown()
    print(p.report["status"])
