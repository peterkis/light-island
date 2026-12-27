"""Create an immutable local pair, with notices from both locked Windows graphs."""
from hashlib import sha256
import json
from pathlib import Path
import re
import sys
from zipfile import ZipFile, ZIP_DEFLATED

EV=Path(__file__).resolve().parents[1]
ROOT=EV.parents[1]
TEMP=EV/"temp"
OLD=EV.parent/"rust-island-gpu-20261226"
VENDOR=ROOT/"native-island/vendor/gpui_renderer_d3d11"


def digest(raw):
    return sha256(raw).hexdigest()


def raw(path):
    return path.read_text(encoding="utf-8-sig").strip()


def dump(name, report):
    with (EV/name).open("x",encoding="utf-8") as f:
        json.dump(report,f,indent=2,ensure_ascii=False)
        f.write("\n")


def licenses():
    crates={}
    for app in ["native-island","business-host"]:
        for entry in json.loads(raw(TEMP/(app+"-deps.json")))["packages"]:
            if entry["name"].startswith("samewave-"):
                continue
            key=(entry["name"],entry["version"],"upstream" if entry["source"] else "local")
            crates.setdefault(key,(entry,[]))[1].append(app)
    local=raw(OLD/"probes/legal/taffy.txt")
    apache=raw(VENDOR/"LICENSE-APACHE")
    kit=next(Path(v[0]["manifest_path"]).parent for v in crates.values() if v[0]["name"]=="gpui-kit-assets")
    i18n=next(Path(v[0]["manifest_path"]).parent for v in crates.values() if v[0]["name"]=="rust-i18n")
    additional={"taffy":local,"seahash":local[local.index("Permission is hereby granted"):],
                "rust-i18n-macro":raw(i18n/"LICENSE"),"rust-i18n-support":raw(i18n/"LICENSE")}
    included={}
    entries=[]
    lines=["Samewave Island  /  Windows x64",
           "The Windows dependency graphs of the island and the on-demand helper are included.",
           "This includes build dependencies. Duplicate notices appear once. Numbers refer to the texts below.",
           "Where no license file shipped with the crate, the Cargo manifest identified the license.",
           "The local GPUI D3D11 integration is described in GPUI-INTEGRATION.md.",
           "Original island artwork and the Kit icons have separate Lucide notices in this directory.",""]
    for (name,version,origin),(entry,targets) in sorted(crates.items()):
        path=Path(entry["manifest_path"]).parent
        texts=[raw(f) for f in sorted(path.iterdir())
               if f.is_file() and re.match("^(LICEN[CS]E|COPYING|NOTICE|COPYRIGHT)",f.name,re.I)]
        if not texts or name=="gpui-kit-assets":
            if name in additional:
                texts.append(additional[name])
            elif "Apache-2.0" in entry["license"]:
                texts.append(apache)
            else:
                raise ValueError("Missing notice: "+name)
        ids=sorted({included.setdefault(text,len(included)+1) for text in texts})
        authors=[re.sub("<.*?>","",a).strip() for a in entry["authors"]]
        lines.append(f"{name} {version}   {origin}   {entry['license']}   "+", ".join(targets)+"  "+" ".join(f"[{i}]" for i in ids))
        if authors:
            lines.append("    "+", ".join(authors))
        if entry["repository"]:
            lines.append("    "+entry["repository"])
        entries.append(dict(crate=name,version=version,origin=origin,targets=targets,copies=ids,license=entry["license"]))
    for text,i in included.items():
        lines.extend(["",f"----- [{i}] -----","",text])
    notices="\n".join(lines).encode("utf-8")
    return notices,(kit/"LICENSE-LUCIDE").read_bytes(),entries


def package(tag):
    assert re.fullmatch("hybrid[0-9a-z-]+",tag)
    folder=ROOT/"dist"/("samewave-island-"+tag)
    archive=folder.with_name(folder.name+"-windows-x64.zip")
    assert not folder.exists() and not archive.exists()
    tree=EV/(tag+"-tree.json")
    for rel,expected in json.loads(raw(tree))["sha256"].items():
        assert digest((ROOT/rel).read_bytes())==expected,rel
    notices,icons,entries=licenses()
    files={}
    info=["Samewave Island  /  Windows x64  /  "+tag,"Local unsigned synthetic prototype.",
          "Rust 1.101.0   GPUI Kit 1.1.0   GPUI 0.3.0   D3D11",
          "Source snapshot  SHA-256  "+digest(tree.read_bytes())]
    for crate,exe in [("native-island","samewave-island.exe"),("business-host","samewave-business.exe")]:
        data=(ROOT/"dist/desktop"/exe).read_bytes()
        assert data==(ROOT/crate/"target/release"/exe).read_bytes()
        files[exe]=data
        info.append(exe+"  SHA-256  "+digest(data))
    files["使用说明.md"]=(EV/"probes/guide.md").read_bytes()
    files["BUILD.txt"]=("\n".join(info)+"\n").encode("ascii")
    files["licenses/LUCIDE-LICENSE.txt"]=(ROOT/"native-island/LUCIDE-LICENSE").read_bytes()
    files["licenses/KIT-LUCIDE-LICENSE.txt"]=icons
    files["licenses/THIRD-PARTY-NOTICES.txt"]=notices
    files["licenses/LICENSE-APACHE"]=(VENDOR/"LICENSE-APACHE").read_bytes()
    files["GPUI-INTEGRATION.md"]=raw(VENDOR/"README.md").replace("](LICENSE-APACHE)","](licenses/LICENSE-APACHE)").encode("utf-8")
    with ZipFile(archive,"x",compression=ZIP_DEFLATED,compresslevel=9) as z:
        for filename,data in files.items():
            target=folder/filename
            target.parent.mkdir(exist_ok=True,parents=True)
            with target.open("xb") as f:
                f.write(data)
            z.write(target,arcname=folder.name+"/"+filename)
    with ZipFile(archive) as z:
        assert z.testzip() is None and len(z.namelist())==len(files)
        for filename,data in files.items():
            assert z.read(folder.name+"/"+filename)==data
    dump(tag+"-licenses.json",dict(sha256=digest(notices),entries=entries))
    receipt=dict(tag=tag,tree=digest(tree.read_bytes()),archive=digest(archive.read_bytes()),
                 output=archive.relative_to(ROOT).as_posix(),size=archive.stat().st_size,
                 files={name:digest(data) for name,data in files.items()},dependencies=len(entries))
    dump(tag+"-delivery.json",receipt)
    print(json.dumps(receipt,indent=2))


if __name__=="__main__":
    if sys.argv[1]=="--check":
        notices,icons,entries=licenses()
        print("crates",len(entries),"notice bytes",len(notices),"Lucide",len(icons))
    else:
        package(sys.argv[1])
