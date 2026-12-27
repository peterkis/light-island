# /// script
# requires-python = ">=3.11"
# dependencies = ["pillow>=10"]
# ///
"""Composite verified native drag recordings at their device-pixel size."""
from pathlib import Path
import hashlib, json, os, subprocess, sys
from PIL import Image, ImageDraw, ImageFont, ImageStat, ImageChops

DIR=Path(__file__).resolve().parent
TASK=DIR.parent
ROOT=TASK.parents[1]
W,H,FPS=1600,940,60
FONTS=Path(os.environ["WINDIR"])/"Fonts"
PAPER="#F7F9FB"
INK="#101C2A"
SEA="#006959"
MUTE="#4B6474"
STAGES=[(0,"合拢"),(17,"向外拖"),(73,"断开"),(94,"自由停放"),(135,"拖回"),(174,"液桥"),(199,"松手"),(236,"合并")]


def digest(p):
    return hashlib.sha256(p.read_bytes()).hexdigest()


def load(p):
    return json.loads(p.read_text(encoding="utf-8"))


def font(pt,strong=False):
    return ImageFont.truetype(str(FONTS/("msyhbd.ttc" if strong else "msyh.ttc")),pt)


def board(solo):
    page=Image.new("RGB",(W,H),PAPER)
    d=ImageDraw.Draw(page)
    d.rounded_rectangle((42,40,116,83),radius=21,fill=INK)
    for j,h in enumerate((9,15,28,19,10)):
        d.rounded_rectangle((56+10*j,62-h//2,61+10*j,62+h//2),radius=2,fill="#93EBD9")
    d.text((140,64),"同频灵动岛",font=font(37,True),fill=INK,anchor="lm")
    d.line((392,39,392,88),fill="#BDD2DF",width=2)
    d.text((425,64),"单独计时" if solo else "活动与计时器",font=font(31,True),fill=INK,anchor="lm")
    d.text((1556,62),"Rust  /  GPUI     ·     合成数据回放",font=font(24),fill=MUTE,anchor="rm")
    # A static backdrop, separate from both measured application surfaces.
    bg=Image.new("RGB",(192,80))
    for y in range(80):
        for x in range(192):
            u,v=x/191,y/79
            start=(151,197,239) if not solo else (163,213,205)
            middle=(200,228,239) if not solo else (209,235,228)
            end=(255,228,197)
            a=(0.3*u+0.7*v)**.76
            b=max(0,1-((u-1.12)**2+(v-.58)**2*.26)**.55*1.4)**1.4
            bg.putpixel((x,y),tuple(round(((1-a)*c+a*m)*(1-b)+b*e) for c,m,e in zip(start,middle,end)))
    page.paste(bg.resize((1536,640),Image.Resampling.BICUBIC),(32,124))
    d.line((32,120,1567,120),fill=INK,width=5)
    d.text((76,706),"计时器可从紧凑岛直接拖出" if solo else "重新靠近时出现液桥，松手归位",fill="#28495C",font=font(26),anchor="lm")
    return page


def main():
    tag=sys.argv[1]
    assert tag.replace("-","").isalnum()
    proof=DIR/("drag-"+tag+".json")
    dest=ROOT/"dist"/("samewave-"+tag+"-liquid.mp4")
    assert not dest.exists() and not proof.exists()
    tmp=TASK/"temp"/("film-"+tag)
    tmp.mkdir()
    stage=tmp/"render.mp4"
    details={"tag":tag,"driver":digest(Path(__file__)),"chapters":[],"rate":FPS,
             "method":"Synthetic pointer input, native client pixels at 2x, separate Rust shadow composited before H.264. Cursor is a diagram of the injected coordinates."}
    command=["ffmpeg","-loglevel","error","-filter_threads","1","-threads","1","-f","rawvideo",
        "-pixel_format","rgb24","-video_size",f"{W}x{H}","-framerate",str(FPS),"-i","pipe:0",
        "-an","-c:v","libx264","-threads","2","-preset","veryfast","-crf","15","-pix_fmt","yuv420p",
        "-vf","scale=out_color_matrix=bt709","-colorspace","bt709","-color_primaries","bt709",
        "-color_trc","bt709","-movflags","+faststart",str(stage)]
    counter=0
    labels=[font(24),font(24,True)]
    note=font(19)
    pointer=Image.new("RGBA",(168,208))
    p=ImageDraw.Draw(pointer)
    pts=[(12,8),(13,180),(51,144),(80,204),(112,186),(82,133),(144,126),(12,8)]
    p.polygon(pts,fill="#162639",outline="white",width=9)
    pointer=pointer.resize((34,42),Image.Resampling.LANCZOS)
    samples=[]
    with subprocess.Popen(command,stdin=subprocess.PIPE,creationflags=subprocess.CREATE_NO_WINDOW) as mux:
        for kind in ["pair2","solo2"]:
            label=tag+"-"+kind
            r=load(TASK/"tether"/(label+".json"))
            assert r["status"]=="PASS" and r["scale"]==2 and r["backends"]["gpu"]["shadows"]
            assert r["exe"]==digest(TASK/"temp"/(tag+".exe"))
            folder=TASK/"temp"/"tether"/label
            inp=folder/"timeline.json"
            assert digest(inp)==r["timeline"]
            frames=load(inp)["frames"]
            preview=board(kind=="solo2")
            batch=hashlib.sha256()
            details["chapters"].append(dict(name=kind,first=counter,frames=len(frames),sha256=r["hash"]))
            for i,item in enumerate(frames):
                image=folder/"gpu"/(item["id"]+".png")
                batch.update(digest(image).encode("ascii"))
                im=preview.copy()
                with Image.open(image) as ink:
                    assert ink.size==(1536,640)
                    im.paste(ink,(32,124),ink)
                d=ImageDraw.Draw(im)
                px,py=item["xy"]
                x,y=32+round(2*px),124+round(2*py)
                hold=12<=i<94 or 129<=i<199
                if hold:
                    d.ellipse((x-13,y-13,x+13,y+13),outline="#59ECD1",width=3)
                im.paste(pointer,(x-1,y-1),pointer)
                active=max(k for k,v in enumerate(STAGES) if v[0]<=i)
                for k,(lo,name) in enumerate(STAGES):
                    high=STAGES[k+1][0] if k+1<len(STAGES) else len(frames)
                    offset=49+k*188
                    line=(offset,806,offset+177,812)
                    d.rounded_rectangle(line,3,fill="#D6E0E6")
                    if i>=lo:
                        d.rounded_rectangle((offset,806,offset+round(177*min(1,(i+1-lo)/(high-lo))),812),3,fill=SEA)
                    d.text((offset+88,849),name,fill=SEA if k==active else MUTE,font=labels[int(k==active)],anchor="mm")
                d.text((50,900),"鼠标图示来自输入坐标    ·    计时器使用同一截止时间    ·    2 倍模拟缩放",font=note,fill=MUTE,anchor="lm")
                d.text((1548,900),f"{i+1:03}  /  {len(frames)}",font=note,fill=MUTE,anchor="rm")
                if i in (0,58,117,192,257):
                    im.save(tmp/f"sample-{counter}.png")
                    samples.append(counter)
                mux.stdin.write(im.tobytes())
                counter+=1
            assert batch.hexdigest()==r["hash"]
        mux.stdin.close()
        assert mux.wait()==0
    meta=json.loads(subprocess.check_output(["ffprobe","-v","error","-show_entries",
        "stream=codec_name,width,height,avg_frame_rate,nb_frames,duration","-of","json",str(stage)]))["streams"][0]
    assert meta["codec_name"]=="h264" and int(meta["nb_frames"])==counter
    assert meta["avg_frame_rate"]=="60/1" and (meta["width"],meta["height"])==(W,H)
    keep="+".join(f"eq(n,{v})" for v in samples)
    subprocess.run(["ffmpeg","-v","error","-xerror","-threads","1","-filter_threads","1",
        "-i",str(stage),"-vf",f"select='{keep}'","-fps_mode","passthrough","-threads","1",str(tmp/"decoded-%02d.png")],check=True)
    errors=[]
    for index,no in enumerate(samples,1):
        a=Image.open(tmp/f"sample-{no}.png").convert("RGB")
        b=Image.open(tmp/f"decoded-{index:02}.png").convert("RGB")
        errors.append(round(sum(ImageStat.Stat(ImageChops.difference(a,b)).mean)/3,3))
    assert max(errors)<4
    stage.rename(dest)
    details.update(stream=meta,previewMeanRgbErrors=errors,sha256=digest(dest),bytes=dest.stat().st_size)
    proof.write_text(json.dumps(details,indent=2)+"\n",encoding="utf-8")
    print(details)


if __name__=="__main__":
    main()
