# Runs only on an isolated, disposable GitHub-hosted Windows runner.
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted') {
    throw 'The installer test requires a disposable Windows runner.'
}
$compiler = "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe"
if (!(Test-Path $compiler)) { throw 'Inno Setup 6 is required' }
$dest = Join-Path $env:RUNNER_TEMP 'Burst installer test'
$env:BURST_PROFILE = Join-Path $env:RUNNER_TEMP 'Burst test data'
$env:BURST_PORT = '59476'
$env:BURST_NO_CLIPBOARD = '1'
$env:BURST_DISABLE_DHT = '1'
$api = 'http://127.0.0.1:59476'
function Invoke-SetupFile([string]$file, [string]$extra) {
    $proc = Start-Process -FilePath $file -ArgumentList "/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /SP- $extra" -PassThru -Wait -WindowStyle Hidden
    if ($proc.ExitCode -ne 0) { throw "Setup $file exited with $($proc.ExitCode)" }
}
function Test-InstalledBurst([bool]$legacy) {
    $binary = Join-Path $dest 'Burst.exe'
    $expected = if ($legacy) { 'previous\target\release\burst-desktop.exe' } else { 'target\release\burst-desktop.exe' }
    if ((Get-FileHash $binary).Hash -ne (Get-FileHash $expected).Hash) { throw 'Wrong installed binary' }
    if (!$legacy) {
        if (Test-Path "$dest\frontend\dist\assets\index-*") {throw 'Legacy scripts or styles still installed'}
        if (Test-Path "$dest\WebView2Loader.dll") {throw 'Legacy loader still installed'}
        if (!(Test-Path "$dest\licenses\Lucide-LICENSE.txt") -or @(Get-ChildItem "$dest\licenses\*-OFL.txt").Count -ne 3) {throw 'Missing licenses'}
    }
    foreach ($name in 'com.burst.download.manager.json','com.burst.download.manager.firefox.json') {
        $manifest = Get-Content -Raw (Join-Path $dest $name) | ConvertFrom-Json
        if ($manifest.path -ne (Join-Path $dest 'native_host.exe') -or !(Test-Path $manifest.path)) { throw 'Bad host manifest' }
    }
    $protocol = (Get-Item 'HKCU:\Software\Classes\magnet\shell\open\command').GetValue('')
    if (!$protocol.Contains($binary)) { throw 'Magnet registration failed' }
    $proc = Start-Process -FilePath $binary -ArgumentList '--headless' -WorkingDirectory $dest -WindowStyle Hidden -PassThru
    try {
        for ($i=0;$i -lt 40;$i++) {
            if ($proc.HasExited) { throw 'Installed process exited early' }
            try { $instance=Invoke-RestMethod "$api/desktop-instance"; break } catch { Start-Sleep -Milliseconds 300 }
        }
        if ($instance.protocol -ne 'burst-desktop-v1') { throw 'Missing installed API' }
        if ($legacy) {
            Invoke-RestMethod "$api/settings" -Method Post -ContentType application/json -Body '{"settings":{"THEME_MODE":"light","ONBOARDING_COMPLETE":true}}' | Out-Null
            Set-Content -Encoding utf8NoBOM "$env:BURST_PROFILE\burst_history.json" '[{"job_id":"preserved","status":"completed"}]'
        } else {
            if ((Invoke-RestMethod "$api/settings").settings.THEME_MODE -ne 'light') {throw 'Lost theme'}
            if ((Invoke-RestMethod "$api/history").history[0].job_id -ne 'preserved') {throw 'Lost history'}
        }
    } finally {
        if (!$proc.HasExited) {Invoke-RestMethod "$api/shutdown" -Method Post | Out-Null}
        if (!$proc.WaitForExit(10000) -or $proc.ExitCode -ne 0) {throw 'Installed shutdown failed'}
    }
}
& $compiler /Qp /FNative installer.iss
if ($LASTEXITCODE) {throw 'Native compiler failed'}
& $compiler /Qp /FPrevious previous\installer.iss
if ($LASTEXITCODE) {throw 'Legacy compiler failed'}
$dir = '/DIR="' + $dest + '"'
Invoke-SetupFile 'previous\Output\Previous.exe' $dir
if (!(Test-Path "$dest\frontend\dist\index.html")) {throw 'Legacy UI missing'}
Test-InstalledBurst $true
Invoke-SetupFile 'Output\Native.exe' $dir
Test-InstalledBurst $false
if (Test-Path "$dest\frontend\dist\index.html") {throw 'Legacy entry point still installed'}
Write-Host 'Upgrade preserved settings, history, manifests and protocol handler'
Invoke-SetupFile "$dest\unins000.exe" ''
if (Test-Path "$dest\Burst.exe") {throw 'Uninstall failed'}
Invoke-SetupFile 'Output\Native.exe' $dir
if (Test-Path "$dest\frontend\dist\index.html") {throw 'Unexpected WebView bundle'}
Test-InstalledBurst $false
Write-Host 'Standalone native install passed'
Invoke-SetupFile "$dest\unins000.exe" ''
