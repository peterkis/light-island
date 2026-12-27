# Run all original comparisons, including the ones that report pixel differences.
# Backend errors and incomplete records are fatal. A complete RED report is
# preserved verbatim, and this script returns failure at the end of the run.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][ValidatePattern('^gpui[0-9]+$')][string]$Tag,
    [Parameter(Mandatory)][ValidateSet('classic','standard')][string]$Appearance
)
$ErrorActionPreference='Stop'
$PSNativeCommandUseErrorActionPreference=$false
$task=Split-Path -Parent $PSScriptRoot
$root=Split-Path -Parent (Split-Path -Parent $task)
if ((Get-Location).Path -ne $root) { throw 'Run from the repository root' }
$temp=Join-Path $task 'temp'
$base=Join-Path $task 'parity'
$app=Join-Path $temp "$Tag.exe"
$appHash=(Get-FileHash -LiteralPath $app -Algorithm SHA256).Hash
$name=if($Appearance -eq 'classic'){$Tag}else{"$Tag-standard"}
$selected=@{}
$allExact=$true
function Confirm-IslandComparisonResult([string]$Path,[int]$ExitCode) {
    if(-not (Test-Path -LiteralPath $Path)){ throw "Missing measurement $Path" }
    $report=Get-Content -Raw -LiteralPath $Path | ConvertFrom-Json -AsHashtable
    if(($report.status -eq 'PASS' -and $ExitCode -eq 0) -or
       ($report.status -eq 'RED' -and $ExitCode -eq 1)) {return $report}
    throw "Measurement ended unexpectedly $Path ($ExitCode)"
}
foreach ($mode in 'cpu','gpu') {
    $label="$name-$mode"
    $log=Join-Path $temp "$label-pixels.log"
    $idFile=Join-Path $temp "$label.id"
    if((Test-Path -LiteralPath $log) -or (Test-Path -LiteralPath $idFile)){throw "Use fresh evidence $label"}
    Write-Output "Comparing $label"
    node scripts/rust-parity.mjs compare $base $app "--renderer=$mode" "--effects=$Appearance" *> $log
    $status=$LASTEXITCODE
    $run=Select-String -LiteralPath $log -Pattern '(run-[0-9TZ-]+)\.json'
    if(@($run).Count -ne 1){Get-Content -LiteralPath $log -Tail 18;throw "Incomplete comparison $label"}
    $id=$run.Matches[0].Groups[1].Value
    $selected[$mode]=$id
    $raw=Confirm-IslandComparisonResult (Join-Path $base "$id.json") $status
    if($raw.sha256 -ne $appHash -or $raw.summary.frames -ne 2354){throw "Unexpected input $label"}
    foreach($t in $raw.tracks){
        if($t.renderer.renderer -ne $mode -or $t.renderer.effects -ne $Appearance){throw "Unexpected renderer $label"}
    }
    Set-Content -LiteralPath $idFile -Value $id
    node scripts/rust-parity.mjs scope $base $id *> (Join-Path $temp "$label-scope.log")
    $scope=Confirm-IslandComparisonResult (Join-Path $base "$id-scope.json") $LASTEXITCODE
    if($scope.required.frames -ne 2279 -or $scope.accepted.frames -ne 75){throw "Wrong frame count $label"}
    if($scope.status -ne 'PASS'){$allExact=$false}
    Write-Output "$label $id scope $($scope.status) exact $($scope.required.exact) changed $($scope.required.changed) abs $($scope.required.absoluteError)"
}
$cpu=$selected.cpu
$gpu=$selected.gpu
node "$task/probes/backend.cjs" $cpu $gpu "matched-$name"
if($LASTEXITCODE){throw 'CPU vs GPU mismatch'}
$motion=Join-Path $base "$gpu-motion.json"
node evidence/rust-island-20261213/animation/check.mjs $base (Join-Path $base "temp/$gpu") $motion
$timeline=Confirm-IslandComparisonResult $motion $LASTEXITCODE
if($timeline.frames -ne 2354 -or $timeline.fields.Count -ne 16){throw 'Incomplete motion check'}
if($timeline.status -ne 'PASS'){$allExact=$false}
node evidence/rust-island-pixel-20261213/histogram.mjs $base $gpu *> (Join-Path $temp "$name-histogram.log")
if($LASTEXITCODE){throw 'Incomplete distribution'}
if($Appearance -eq 'classic' -and $timeline.status -eq 'PASS'){
    node "$task/accuracy.mjs" $gpu
    if($LASTEXITCODE){throw 'Accuracy analysis failed'}
}
if(-not $allExact){Write-Output "Original comparison remains RED for $name";exit 1}
