# Disposable Windows runner only. Never install on a developer's PC.
[CmdletBinding()]
param([Parameter(Mandatory)][string]$Candidate)
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:EASYPDF_TEST_RUNNER -ne 'github-hosted' -or
    $env:RUNNER_OS -ne 'Windows' -or $env:GITHUB_REPOSITORY -ne 'LFA-Asteriti/easyPDF') {
    throw 'Only run on a disposable GitHub-hosted Windows runner for easyPDF.'
}
if ((Get-Process -Name easypdf -ErrorAction SilentlyContinue) -or
    (Test-Path 'HKCU:\Software\Twinba\easyPDF') -or (Test-Path 'HKLM:\Software\Twinba\easyPDF')) {
    throw 'Expected an empty Windows profile.'
}
# Use an HWND swap chain on the virtual display, including when WARP is the only adapter.
$env:WGPU_DX12_PRESENTATION_SYSTEM = 'Hwnd'
$Candidate = (Resolve-Path -LiteralPath $Candidate).Path
if ([IO.Path]::GetFileName($Candidate) -ne 'easypdf-0.1.7-windows-x64.msi') { throw 'Wrong candidate' }
$work = New-Item -ItemType Directory -Path (Join-Path $env:RUNNER_TEMP ("upgrade-" + [guid]::NewGuid().ToString('N')))
$old = Join-Path $work.FullName 'previous.msi'
Invoke-WebRequest -Uri 'https://github.com/LFA-Asteriti/easyPDF/releases/download/v0.1.6/easypdf-0.1.6-windows-x64.msi' -OutFile $old
if ((Get-FileHash $old -Algorithm SHA256).Hash -ne 'D96A65DE426D14C8FD42223B7A9242F6EEF610C423F9112CF1EA08A9D972BC63') {
    throw 'Previous installer checksum mismatch.'
}
$folder = Join-Path $env:LOCALAPPDATA 'Programs\easyPDF upgrade test'
$exe = Join-Path $folder 'easypdf.exe'
$cli = Join-Path $folder 'easypdf-cli.exe'
$fixture = Join-Path $work.FullName 'one.pdf'
$pdf = "%PDF-1.4`n"
$offsets = @()
foreach ($body in @('<< /Type /Catalog /Pages 2 0 R >>','<< /Type /Pages /Count 1 /Kids [3 0 R] >>','<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 400] /Resources << >> >>')) {
    $offsets += $pdf.Length
    $pdf += "$($offsets.Count) 0 obj`n$body`nendobj`n"
}
$pdf += "xref`n0 4`n0000000000 65535 f `n"
foreach ($offset in $offsets) { $pdf += ('{0:0000000000} 00000 n ' -f $offset) + "`n" }
$pdf += "trailer`n<< /Size 4 /Root 1 0 R >>`nstartxref`n$($pdf.IndexOf('xref'))`n%%EOF`n"
[IO.File]::WriteAllText($fixture, $pdf, [Text.Encoding]::ASCII)
function Invoke-UpgradeCheck([string]$Msi, [string]$Label) {
    Write-Output "MSI $Label started"
    $log = Join-Path $work.FullName "$Label.log"
    $arguments = '/i "{0}" /qn /norestart ALLUSERS=2 MSIINSTALLPERUSER=1 /L*v "{1}"' -f $Msi,$log
    if ($Label -eq 'baseline') { $arguments += ' INSTALLFOLDER="' + $folder + '"' }
    $installer = Start-Process msiexec.exe -ArgumentList $arguments -WindowStyle Hidden -PassThru
    if (!$installer.WaitForExit(240000)) { throw "Timeout for $Label" }
    Write-Output "MSI $Label returned $($installer.ExitCode)"
    if ($Label -eq 'unsaved') {
        if ($installer.ExitCode -ne 1603 -or !(Select-String -Path $log -Quiet -SimpleMatch 'Save your work and close easyPDF before continuing setup.')) {
            throw "Expected a refusal from BlockOpenEasyPdf, got $($installer.ExitCode)"
        }
    } elseif ($installer.ExitCode -ne 0) { throw "$Label failed with $($installer.ExitCode)" }
}
function Assert-InstalledVersion([string]$Version) {
    $actual = (Get-Item -LiteralPath $exe).VersionInfo.ProductVersion
    if ($actual -notmatch ('^' + [regex]::Escape($Version) + '($|[.+-])')) { throw "Unexpected binary version $actual" }
    if (((& $cli --version | Select-Object -First 1) -ne "easypdf-cli $Version") -or $LASTEXITCODE) { throw 'CLI version mismatch' }
}
function Wait-EditorWindow([Diagnostics.Process]$App) {
    $deadline = [DateTime]::UtcNow.AddSeconds(50)
    do {
        $App.Refresh()
        if ($App.HasExited) { throw 'Editor exited before window initialization' }
        if ($App.MainWindowHandle -ne [IntPtr]::Zero -and $App.Responding) {
            $handle = $App.MainWindowHandle
            Start-Sleep -Seconds 5
            $App.Refresh()
            if (!$App.HasExited -and $App.MainWindowHandle -eq $handle -and $App.Responding) { return }
        }
        Start-Sleep -Milliseconds 500
    } while ([DateTime]::UtcNow -lt $deadline)
    throw 'No responsive editor window'
}
function New-EditorChannel {
    $listener = [Net.Sockets.TcpListener]::new([Net.IPAddress]::Loopback, 0)
    $listener.Start()
    try { $port = [string]$listener.LocalEndpoint.Port } finally { $listener.Stop() }
    $env:EASYPDF_CONTROL_TOKEN = [Convert]::ToHexString([Security.Cryptography.RandomNumberGenerator]::GetBytes(32)).ToLowerInvariant()
    return $port
}
function Wait-EditorState([Diagnostics.Process]$App,[string]$Control,[bool]$Dirty) {
    $until = [DateTime]::UtcNow.AddSeconds(120)
    $reported = 'waiting for control port'
    Write-Output "Waiting for $case editor state, dirty=$Dirty"
    do {
        if ($App.HasExited) { throw "Editor exited with $($App.ExitCode)" }
        if ($Control) {
            $reply = & $cli ui --control $Control state 2>&1
            $reported = "CLI exit $LASTEXITCODE"
            if ($LASTEXITCODE) {
                # Never print the raw diagnostic, which might contain credentials.
                $detail = $reply -join ' '
                if ($detail -match 'not being drawn|not drawn|covered') { $reported += ' (render timeout)' }
                elseif ($detail -match 'refused|connect|10061') { $reported += ' (connection)' }
                elseif ($detail -match 'timeout|timed out|deadline') { $reported += ' (timeout)' }
                elseif ($detail -match 'permission|denied') { $reported += ' (permission)' }
            } else {
                $json = $reply | Where-Object { $_ -is [string] } | ConvertFrom-Json
                $state = if ($json.result) { $json.result } else { $json }
                $reported = "documents=$(@($state.documents).Count), active=$(@($state.documents | Where-Object active).Count), dirty=$(@($state.documents | Where-Object dirty).Count)"
                if ($state.documents | Where-Object { $_.active -and $_.pages -eq 1 -and $_.dirty -eq $Dirty }) { return }
            }
        }
        Start-Sleep -Milliseconds 500
    } while ([DateTime]::UtcNow -lt $until)
    $App.Refresh()
    throw "No matching PDF for $case, dirty=$Dirty ($reported, window=$($App.MainWindowHandle -ne [IntPtr]::Zero), responding=$($App.Responding))"
}
Invoke-UpgradeCheck $old baseline
Assert-InstalledVersion '0.1.6'
# Exercise an interactive editor window on the disposable desktop. A hidden
# window may never expose the main HWND needed for a normal WM_CLOSE.
foreach ($case in 'unsaved','clean') {
    $channel = New-EditorChannel
    # Isolate recovery data between the intentionally interrupted and clean runs.
    $originalLocalData = $env:LOCALAPPDATA
    try {
        $env:LOCALAPPDATA = (New-Item -ItemType Directory -Path (Join-Path $work.FullName "profile-$case")).FullName
        $app = Start-Process -FilePath $exe -ArgumentList @('--new-window','--control',('"{0}"' -f $channel),('"{0}"' -f $fixture)) -WindowStyle Normal -PassThru
    } finally {
        $env:LOCALAPPDATA = $originalLocalData
    }
    try {
        Wait-EditorState $app $channel $false
        Wait-EditorWindow $app
        if ($case -eq 'unsaved') {
            & $cli ui --control $channel command id=page.rotate | Out-Null
            if ($LASTEXITCODE) { throw 'Could not edit synthetic PDF' }
            Wait-EditorState $app $channel $true
            Invoke-UpgradeCheck $Candidate unsaved
            Wait-EditorState $app $channel $true
            Assert-InstalledVersion '0.1.6'
            Write-Output 'PASS Windows Installer blocked replacement with unsaved edits.'
        } else {
            Invoke-UpgradeCheck $Candidate clean
            if (!$app.WaitForExit(15000) -or $app.ExitCode -ne 0) { throw 'Editor did not exit cleanly' }
            Assert-InstalledVersion '0.1.7'
            Write-Output 'PASS Windows Installer gracefully closed 0.1.6, preserved its path and installed 0.1.7.'
        }
    } finally {
        # Only the disposable test process opened above, after the assertion, on this ephemeral VM.
        if (!$app.HasExited -and $app.Path -eq $exe) { $app.Kill(); $app.WaitForExit() }
    }
}

# The installed 0.1.7 uses a port and an ephemeral token instead of a control file.
$port = New-EditorChannel
$updated = $null
try {
    $updated = Start-Process -FilePath $exe -ArgumentList @('--new-window','--control',$port,('"{0}"' -f $fixture)) -WindowStyle Normal -PassThru
    $until = [DateTime]::UtcNow.AddSeconds(100)
    $found = $false
    do {
        if ($updated.HasExited) { throw 'Installed 0.1.7 exited before opening the PDF' }
        $reply = & $cli ui --control $port state 2>$null
        if (!$LASTEXITCODE) {
            $json = $reply | ConvertFrom-Json
            $state = if ($json.result) { $json.result } else { $json }
            $found = @($state.documents | Where-Object { $_.active -and $_.name -eq 'one.pdf' -and $_.pages -eq 1 -and $_.dirty -eq $false }).Count -eq 1
        }
        if (!$found) { Start-Sleep -Milliseconds 600 }
    } while (!$found -and [DateTime]::UtcNow -lt $until)
    if (!$found) { throw 'Installed editor did not open the synthetic PDF' }
    Wait-EditorWindow $updated
    if (!$updated.CloseMainWindow() -or !$updated.WaitForExit(45000) -or $updated.ExitCode -ne 0) { throw 'Installed editor did not close normally' }
    Write-Output 'PASS Installed GUI 0.1.7 opened one.pdf and closed without pending edits.'
} finally {
    Remove-Item Env:EASYPDF_CONTROL_TOKEN -ErrorAction SilentlyContinue
    if ($updated -and !$updated.HasExited -and $updated.Path -eq $exe) { $updated.Kill(); $updated.WaitForExit() }
}
# Test the manual rollback path on this disposable runner only.
$remove = Start-Process msiexec.exe -ArgumentList ('/x "{0}" /qn /norestart' -f $Candidate) -WindowStyle Hidden -PassThru
if (!$remove.WaitForExit(120000) -or $remove.ExitCode -ne 0 -or (Test-Path -LiteralPath $exe)) {
    throw 'Could not remove the candidate for the rollback test.'
}
Invoke-UpgradeCheck $old baseline
Assert-InstalledVersion '0.1.6'
Write-Output 'PASS Windows rollback from 0.1.7 to 0.1.6.'
