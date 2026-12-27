param(
 [switch]$Legacy,
 [switch]$IslandOnly,
 [switch]$WorkbenchOnly,
 [ValidateRange(1024,65535)][int]$SourcePort=0,
 [ValidateSet('cpu','gpu','auto')][string]$Renderer='cpu',
 [ValidateSet('auto','cpu')][string]$BusinessRenderer='auto',
 [ValidateRange(0,300000)][int]$BusinessIdleMs=30000
)
$ErrorActionPreference='Stop'
$taskRoot=Split-Path $PSScriptRoot -Parent
if($IslandOnly -and $WorkbenchOnly){throw 'Choose one launch target'}
$folder=Join-Path $taskRoot 'dist\desktop'
if($Legacy -and !$WorkbenchOnly -and !(Test-Path -LiteralPath (Join-Path $folder 'samewave-island-legacy.exe'))){
 throw 'Run npm run desktop:build:legacy to install the optional legacy reference'
}
if(!$Legacy -and !$WorkbenchOnly -and !(Test-Path -LiteralPath (Join-Path $folder 'samewave-business.exe'))){
 Write-Warning 'Run npm run desktop:build:island to enable AI Q&A and report search. Personal tools remain available.'
}
$port=if($SourcePort){$SourcePort}elseif($Legacy){17321}else{17322}
$oldPort=$env:ISLAND_DEMO_PORT;$oldSource=$env:ISLAND_DEMO_URL
$env:ISLAND_DEMO_PORT=[string]$port;$env:ISLAND_DEMO_URL="ws://127.0.0.1:$port/events"
try{foreach($kind in @('workbench','island')){
 if(($kind -eq 'workbench' -and $IslandOnly)-or($kind -eq 'island' -and $WorkbenchOnly)){continue}
 $exe=Join-Path $folder "samewave-$kind.exe"
 if(-not(Test-Path -LiteralPath $exe)){throw 'Run npm run desktop:build first'}
 $start=@{FilePath=$exe;WorkingDirectory=$folder;WindowStyle='Hidden'}
 if($Legacy){$start.ArgumentList=@('--legacy')}
 elseif($kind -eq 'island'){
  $start.ArgumentList=@("--renderer=$Renderer","--business-renderer=$BusinessRenderer","--business-idle-ms=$BusinessIdleMs")
 }
 Start-Process @start
}
}finally{$env:ISLAND_DEMO_PORT=$oldPort;$env:ISLAND_DEMO_URL=$oldSource}
