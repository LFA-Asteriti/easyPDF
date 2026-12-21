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
$Candidate = (Resolve-Path -LiteralPath $Candidate).Path
if ([IO.Path]::GetFileName($Candidate) -ne 'easypdf-0.1.6-windows-x64.msi') { throw 'Wrong candidate' }
$work = New-Item -ItemType Directory -Path (Join-Path $env:RUNNER_TEMP ("upgrade-" + [guid]::NewGuid().ToString('N')))
$old = Join-Path $work.FullName 'previous.msi'
Invoke-WebRequest -Uri 'https://github.com/LFA-Asteriti/easyPDF/releases/download/v0.1.5/easypdf-0.1.5-windows-x64.msi' -OutFile $old
if ((Get-FileHash $old -Algorithm SHA256).Hash -ne 'EAFE88885EFD9753480A04B544ACD9985210904FD859C32698E3E484CFD17ED8') {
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
    $log = Join-Path $work.FullName "$Label.log"
    $arguments = '/i "{0}" /qn /norestart ALLUSERS=2 MSIINSTALLPERUSER=1 /L*v "{1}"' -f $Msi,$log
    if ($Label -eq 'baseline') { $arguments += ' INSTALLFOLDER="' + $folder + '"' }
    $installer = Start-Process msiexec.exe -ArgumentList $arguments -WindowStyle Hidden -PassThru
    if (!$installer.WaitForExit(240000)) { throw "Timeout for $Label" }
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
function Wait-EditorState([Diagnostics.Process]$App,[string]$Control,[bool]$Dirty) {
    $until = [DateTime]::UtcNow.AddSeconds(100)
    do {
        if ($App.HasExited) { throw "Editor exited with $($App.ExitCode)" }
        if (Test-Path -LiteralPath $Control) {
            $reply = & $cli ui --control $Control state 2>$null
            if (!$LASTEXITCODE) {
                $json = $reply | ConvertFrom-Json
                $state = if ($json.result) { $json.result } else { $json }
                if ($state.documents | Where-Object { $_.active -and $_.pages -eq 1 -and $_.dirty -eq $Dirty }) { return }
            }
        }
        Start-Sleep -Milliseconds 500
    } while ([DateTime]::UtcNow -lt $until)
    throw 'Expected an active one-page PDF in the requested edit state.'
}
Invoke-UpgradeCheck $old baseline
Assert-InstalledVersion '0.1.5'
foreach ($case in 'unsaved','clean') {
    $channel = Join-Path $work.FullName "$case.json"
    $app = Start-Process -FilePath $exe -ArgumentList @('--new-window','--control',('"{0}"' -f $channel),('"{0}"' -f $fixture)) -WindowStyle Hidden -PassThru
    try {
        Wait-EditorState $app $channel $false
        if ($case -eq 'unsaved') {
            & $cli ui --control $channel command id=page.rotate | Out-Null
            if ($LASTEXITCODE) { throw 'Could not edit synthetic PDF' }
            Wait-EditorState $app $channel $true
            Invoke-UpgradeCheck $Candidate unsaved
            Wait-EditorState $app $channel $true
            Assert-InstalledVersion '0.1.5'
            Write-Output 'PASS Windows Installer blocked replacement with unsaved edits.'
        } else {
            Invoke-UpgradeCheck $Candidate clean
            if (!$app.WaitForExit(15000) -or $app.ExitCode -ne 0) { throw 'Editor did not exit cleanly' }
            Assert-InstalledVersion '0.1.6'
            Write-Output 'PASS Windows Installer gracefully closed 0.1.5, preserved its path and installed 0.1.6.'
        }
    } finally {
        # Only the disposable test process opened above, after the assertion, on this ephemeral VM.
        if (!$app.HasExited -and $app.Path -eq $exe) { $app.Kill(); $app.WaitForExit() }
    }
}
