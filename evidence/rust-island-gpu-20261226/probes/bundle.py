"""Package only the maintained standalone Windows Rust executable and notices."""
from pathlib import Path
import hashlib, json, re, sys, zipfile

TASK=Path(__file__).resolve().parents[1]
ROOT=TASK.parents[1]
tag=sys.argv[1]
assert re.fullmatch('gpui[0-9a-z]+',tag)


def digest(data):
    return hashlib.sha256(data).hexdigest()


def load(p):
    return json.loads(p.read_text(encoding='utf-8'))


exe=ROOT/'dist/desktop/samewave-island.exe'
data=exe.read_bytes()
assert data==(ROOT/'native-island/target/release'/exe.name).read_bytes()
assert data==(TASK/'temp'/('release-'+tag)/exe.name).read_bytes()
tree=TASK/(tag+'-tree.json')
for name,expected in load(tree)['sha256'].items():
    assert digest((ROOT/name).read_bytes())==expected,name
folder=ROOT/'dist'/('samewave-island-'+tag)
archive=folder.with_name(folder.name+'-windows-x64.zip')
assert not folder.exists() and not archive.exists()
licenses=TASK/'temp/THIRD-PARTY-NOTICES.txt'
assert digest(licenses.read_bytes())==load(TASK/'dependencies.json')['sha256']
files={
    exe.name:data,
    '使用说明.md':(TASK/'probes/portable-guide.md').read_bytes(),
    'GPUI-INTEGRATION.md':(ROOT/'native-island/vendor/gpui_renderer_d3d11/README.md').read_text(
        encoding='utf-8').replace('](LICENSE-APACHE)','](licenses/LICENSE-APACHE)').encode('utf-8'),
    'licenses/LICENSE-APACHE':(ROOT/'native-island/vendor/gpui_renderer_d3d11/LICENSE-APACHE').read_bytes(),
    'licenses/LUCIDE-LICENSE.txt':(ROOT/'native-island/LUCIDE-LICENSE').read_bytes(),
    'licenses/THIRD-PARTY-NOTICES.txt':licenses.read_bytes(),
    'BUILD.txt':('Samewave Island   /   Windows x64   /   '+tag+'\nStandalone unsigned local build\n'+
                 'Rust 1.101.0   /   GPUI 0.3.0   /   Direct3D 11\n'+
                 'Source manifest SHA-256    '+digest(tree.read_bytes())+'\n'+
                 'Executable SHA-256         '+digest(data)+'\n').encode('ascii'),
}
with zipfile.ZipFile(archive,'x',zipfile.ZIP_DEFLATED,compresslevel=9) as z:
    for name,contents in files.items():
        file=folder/name
        file.parent.mkdir(exist_ok=True,parents=True)
        with file.open('xb') as dest:
            dest.write(contents)
        z.write(file,arcname=folder.name+'/'+name)
with zipfile.ZipFile(archive,'r') as z:
    assert z.testzip() is None and len(z.namelist())==len(files)
    for name,contents in files.items():
        assert z.read(folder.name+'/'+name)==contents
report={'tag':tag,'exe':digest(data),'size':len(data),'tree':digest(tree.read_bytes()),
        'output':archive.relative_to(ROOT).as_posix(),'archive':digest(archive.read_bytes()),
        'archiveSize':archive.stat().st_size,'files':{k:digest(v) for k,v in files.items()}}
with (TASK/(tag+'-delivery.json')).open('x',encoding='utf8') as f:
    json.dump(report,f,ensure_ascii=False,indent=2)
    f.write('\n')
print(report['exe'],len(data),report['archive'],report['archiveSize'])
