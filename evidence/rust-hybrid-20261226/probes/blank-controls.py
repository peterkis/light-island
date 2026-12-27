"""Prove the previous Win32 HWND, input, undo history and rows have gone."""
from types import SimpleNamespace
from variant import bind,d,ev,sys

C,W,u=d.C,d.W,d.USER
ENUM=d.native["ENUM"]
req=d.require
u.GetClassNameW.argtypes=[W.HWND,W.LPWSTR,C.c_int]
u.GetWindowTextLengthW.argtypes=[W.HWND]
u.SendMessageTimeoutW.argtypes=[W.HWND,W.UINT,W.WPARAM,W.LPARAM,W.UINT,W.UINT,C.POINTER(C.c_size_t)]

def form_windows(pid):
    found=[]
    @ENUM
    def visit(h, _):
        if d.owner(h)==pid:
            name=C.create_unicode_buffer(96)
            if u.GetClassNameW(h,name,len(name)) and name.value=="Samewave.Business.Compatible":
                found.append(h)
        return True
    u.EnumWindows(visit,0)
    return found

def count(ctrl,pid,message):
    req(ctrl and d.owner(ctrl)==pid,"Wrong control owner")
    result=C.c_size_t()
    req(u.SendMessageTimeoutW(ctrl,message,0,0,2,1500,C.byref(result)),"Missing control reply")
    return int(result.value)

def examine(h,pid):
    req(not u.IsWindowVisible(h) and d.owner(h)==pid and u.GetWindowTextLengthW(h)==0,"Presented window was hidden rather than destroyed")
    query=u.GetDlgItem(h,2)
    listing=u.GetDlgItem(h,8)
    body=u.GetDlgItem(h,9)
    values=dict(inputLength=count(query,pid,14),canUndo=count(query,pid,0xc6),
                outputRowsOrLength=count(body,pid,0x18b if listing else 14),
                results=count(listing,pid,0x18b) if listing else 0,
                windowSession=d.diag(h,'Window'),visible=u.IsWindowVisible(h))
    req(not any(values.values()),"Prepared controls already contain state")
    return d.REPORTS if listing else d.ASK,values

def run(p):
    p.launch("--business-renderer=cpu","--business-idle-ms=2500")
    a=p.show(d.ASK,2)
    p.type(a,"快捷键")
    p.key(a,13)
    p.expect(a,"Phase",3,10)
    p.type(a,"合成草稿")
    b=p.show(d.REPORTS,2)
    p.expect(b,"Rows",1200)
    p.type(b,"DEMO-1200")
    p.expect(b,"Rows",1)
    p.key(b,13)
    p.expect(b,"Items",4)
    pid=p.helper().pid
    req(count(u.GetDlgItem(a,2),pid,14)==4 and count(u.GetDlgItem(a,9),pid,14)>0,"Missing positive control")
    req(count(u.GetDlgItem(b,8),pid,0x18b)==1 and count(u.GetDlgItem(b,9),pid,0x18b)>0,"Missing report rows")
    p.close(b)
    p.settle(.32)
    req(form_windows(pid)==[a],"Preparing controls while the companion is open")
    p.close(a)
    def complete():
        # A top-level window is enumerable during CreateWindowEx. Wait
        # for the last child as well, then require each actual HWND below.
        found=form_windows(pid)
        return len(found)==2 and all(u.GetDlgItem(h,10) and d.owner(u.GetDlgItem(h,10))==pid for h in found)
    p.await_("two complete empty control groups",complete,1.8)
    active={}
    for h in form_windows(pid):
        req(h not in (a,b) and not u.IsWindow(a) and not u.IsWindow(b),"Original HWND retained")
        kind,values=examine(h,pid)
        active[kind]=h
        p.passed("new control group has no editor, read or session state",tool=kind,**values)
    req(len(active)==2,"Missing one of the groups")
    for tool in [d.REPORTS,d.ASK]:
        h=p.show(tool,2)
        req(active[tool]==h and d.diag(h,"Prepared")==1,"Did not consume prepared controls")
        p.expect(h,"Input",0)
        if tool==d.ASK:
            p.expect(h,"Output",0)
            p.expect(h,"Phase",1)
        else:
            p.expect(h,"Rows",1200)
            p.expect(h,"Items",0)
            p.expect(h,"Expiry",0)
    p.passed("fresh sessions bound once, both input controls empty",pid=pid)
    p.close(active[d.ASK])
    p.close(active[d.REPORTS])
    p.retired()
    req(not form_windows(pid),"Control group survived host exit")
    p.stop("island")

if __name__=="__main__":
    tag,name=sys.argv[1:]
    if tag!="installed":
        bind(tag)
    path=(ev/name).resolve()
    assert path.parent==ev and not path.exists()
    path.mkdir()
    args=SimpleNamespace(business_sha=d.sha(d.HOST),island_sha=d.sha(d.ISLAND),suite="empty-controls")
    p=d.Probe(path,17330,args)
    try:
        p.setup()
        run(p)
        p.report["status"]="PASS"
    except Exception as error:
        p.report["failure"]=str(error)
        raise
    finally:
        p.teardown()
    print(p.report["status"],flush=True)
