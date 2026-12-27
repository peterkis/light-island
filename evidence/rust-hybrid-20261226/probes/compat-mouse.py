"""Real mouse hit testing and keyboard navigation on the Win32 virtual report list."""
from variant import bind,d,sys,ev
from types import SimpleNamespace

def test(p):
    p.launch("--business-renderer=cpu","--business-idle-ms=650")
    h=p.show(d.REPORTS,2)
    p.expect(h,"Rows",1200)
    u=d.USER
    listing=u.GetDlgItem(h,8)
    d.require(listing and d.owner(listing)==p.helper().pid,"No virtual native list")
    scale=u.GetDpiForWindow(h)/96.
    def point(index):
        x,y,_,_=d.bounds(h)
        x0,y0,_,_=d.bounds(listing)
        return (x0-x)/scale+45,(y0-y)/scale+15+31*index
    p.click(h,*point(0))
    p.expect(h,"Selection",1)
    p.expect(h,"Items",4)
    p.click(h,*point(1))
    p.expect(h,"Selection",2)
    p.expect(h,"Items",3)
    p.passed("click first and second native rows")
    p.key(h,27)
    p.expect(h,"Items",0)
    p.position(h,*point(2))
    for i in range(8):
        p.wheel(h)
        p.settle(.05)
    peek=lambda:u.SendMessageW(listing,0x18e,0,0)
    trace=[peek()]
    height=u.SendMessageW(listing,417,0,0)
    d.require(height==round(31*scale),"Unexpected native list row height")
    for _ in range(10):
        p.settle(.05)
        trace.append(peek())
        if len(trace)>=5 and trace[-4:]==[trace[-1]]*4:
            break
    top=peek()
    d.require(top>0 and trace[-4:]==[top]*4,"No stable scrolled viewport")
    p.position(h,*point(2))
    x,y,_,_=d.bounds(listing)
    dx,dy=p.last[0]-x,p.last[1]-y
    slot=u.SendMessageW(listing,425,0,(dy<<16)|dx)
    d.require(slot==top+2 and peek()==top,"Native pointer disagrees with scrolled row")
    p.picture(h,"native-after-scroll")
    p.click(h,*point(2))
    active=u.SendMessageW(listing,392,0,0)
    p.report["targetRow"]=dict(scrollTrace=trace,topBefore=top,hit=slot,selectedNative=active,
        topAfter=peek(),activated=d.diag(h,"Selection"),rowHeight=height)
    p.save()
    d.require(active==slot,"Mouse did not select its original hit")
    p.expect(h,"Selection",top+3)
    p.passed("click after wheel uses visible slot",top=top,slot=top+3)
    p.key(h,17,ord("L"))
    p.type(h,"血常规")
    p.expect(h,"Rows",600)
    p.expect(h,"Items",0)
    p.click(h,*point(0))
    p.expect(h,"Selection",1)
    p.expect(h,"Items",4)
    p.passed("filtered native list repositions and resolves selection")
    p.close(h)
    p.retired()
    p.stop("island")

if __name__=="__main__":
    tag,name=sys.argv[1:]
    if tag!="installed":
        bind(tag)
    path=(ev/name).resolve()
    d.require(path.parent==ev and not path.exists(),"Use a fresh directory")
    path.mkdir()
    p=d.Probe(path,17330,SimpleNamespace(business_sha=d.sha(d.HOST),island_sha=d.sha(d.ISLAND),suite="compat-mouse"))
    try:
        p.setup()
        test(p)
        p.report["status"]="PASS"
    except Exception as err:
        p.report["failure"]=str(err)
        raise
    finally:
        p.teardown()
    print(p.report["status"],flush=True)
