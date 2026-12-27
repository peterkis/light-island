param([string]$type)
$ErrorActionPreference = "Stop"
Set-Location $PSScriptRoot
$root=(Resolve-Path "../../..").Path
$deps = "$root/native-island/target/release/deps"
$env:TEMP=(Resolve-Path "./temp").Path
$env:TMP=$env:TEMP
if ($type -ne 'before') {
 New-Item "temp/$type/strokes" -ItemType Directory | Out-Null
 Copy-Item "$root/native-island/src/strokes.rs" "temp/$type/strokes.rs"
 Copy-Item "$root/native-island/src/strokes/arc_length.rs" "temp/$type/strokes/arc_length.rs"
}
Copy-Item probe.rs "temp/$type/probe.rs"
$extra = @()
if ($type -eq "before") { $extra=@("--cfg","before","-A","unused-variables") }
rustc --edition 2021 -C opt-level=2 -C panic=abort -C debuginfo=0 -L "dependency=$deps" --extern "tiny_skia=$deps/libtiny_skia-ed245d5c7416175d.rlib" @extra -o "temp/$type/probe.exe" "temp/$type/probe.rs"
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
Get-FileHash "temp/$type/strokes.rs" | Select-Object -ExpandProperty Hash
if ($type -ne "before") {
 rustc --test --edition 2021 -C opt-level=1 -C debuginfo=0 -L "dependency=$deps" --extern "tiny_skia=$deps/libtiny_skia-1f9abab2ee444829.rlib" -o "temp/$type/tests.exe" "temp/$type/probe.rs"
 if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
 & "temp/$type/tests.exe" | Tee-Object -FilePath "temp/$type/tests.log"
 if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
}
