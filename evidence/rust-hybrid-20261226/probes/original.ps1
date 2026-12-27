# Recompute the reference comparison with the new QA binary and frozen,
# individually verified original inputs. A completed nonzero difference
# remains RED. A harness or rendering failure aborts immediately.
param([Parameter(Mandatory)][string]$Binary,[ValidatePattern('^[a-z0-9-]*$')][string]$Label='')
$suffix=if($Label){"-$Label"}else{''}
$ErrorActionPreference='Stop'
$PSNativeCommandUseErrorActionPreference=$false
$ev=Split-Path -Parent $PSScriptRoot
$root=Split-Path -Parent (Split-Path -Parent $ev)
$path=Join-Path $ev 'original'
$exe=(Resolve-Path $Binary).Path
$sha=(Get-FileHash -LiteralPath $exe).Hash.ToLowerInvariant()
if((Get-Location).Path -ne $root -or !(Test-Path "$path/frozen-reference.json")){throw 'Missing owned reference or project root'}
$records=[ordered]@{}
$red=$false
foreach ($mode in 'classic','standard') {
    $previous=@(Get-ChildItem $path -Filter 'run-*.json' -File|ForEach-Object{$_.Name})
    node scripts/rust-parity.mjs compare $path $exe --renderer=cpu "--effects=$mode" *> "$ev/temp/original$suffix-$mode.log"
    $code=$LASTEXITCODE
    $new=@(Get-ChildItem $path -Filter 'run-*.json' -File|Where-Object{$_.Name -notin $previous})
    if($new.Count -ne 1){Get-Content "$ev/temp/original$suffix-$mode.log" -Tail 12;throw 'Incomplete raw comparison'}
    $run=$new[0].BaseName
    $raw=Get-Content -LiteralPath $new[0].FullName -Raw|ConvertFrom-Json -Depth 100
    if($raw.sha256 -ne $sha -or $raw.tracks.Count -ne 8 -or $raw.summary.frames -ne 2354 -or $code -ne [int]($raw.status -eq 'RED')){throw 'Bad raw evidence'}
    node scripts/rust-parity.mjs scope $path $run *> "$ev/temp/original$suffix-$mode-scope.log"
    $scopeCode=$LASTEXITCODE
    $scope=Get-Content "$path/$run-scope.json" -Raw|ConvertFrom-Json -Depth 100
    if($scope.required.frames -ne 2279 -or $scope.accepted.frames -ne 75 -or $scopeCode -ne [int]($scope.status -eq 'RED')){throw 'Incomplete scope evidence'}
    $records[$mode]=[ordered]@{run=$run;rawStatus=$raw.status;compareExit=$code;scopeStatus=$scope.status;scopeExit=$scopeCode;required=$scope.required;accepted=$scope.accepted;geometry=$scope.geometry}
    if($code -or $scopeCode){$red=$true}
    node scripts/rust-parity.mjs viewer $path $run *> "$ev/temp/original$suffix-$mode-viewer.log"
    if($LASTEXITCODE){throw 'Viewer generation failed'}
    node scripts/rust-parity.mjs review $path $run *> "$ev/temp/original$suffix-$mode-review.log"
    if($LASTEXITCODE){Get-Content "$ev/temp/original$suffix-$mode-review.log" -Tail 11;throw 'Viewer verification failed'}
    "$mode $run required exact $($scope.required.exact)/$($scope.required.frames) pixels different $($scope.required.changed)/$($scope.required.visible) scope $($scope.status)"
}
if((Get-FileHash -LiteralPath $exe).Hash.ToLowerInvariant() -ne $sha){throw 'QA binary changed'}
$report=[ordered]@{renderer='cpu';executable=$sha;reference=(Get-FileHash "$path/capture.json").Hash;comparisons=$records}
$report|ConvertTo-Json -Depth 15|Out-File "$path/scope$suffix.json" -NoClobber -Encoding utf8
if($red){exit 1}
