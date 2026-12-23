param([Parameter(Mandatory = $true)] [string] $OutputPath)
$ErrorActionPreference = 'Stop'
$compiler = Join-Path ([Environment]::GetFolderPath('Windows')) 'Microsoft.NET\Framework\v4.0.30319\csc.exe'
[void](New-Item -ItemType Directory -Force -Path (Split-Path -Parent $OutputPath))
& $compiler /nologo /noconfig /target:winexe /platform:anycpu /optimize+ /warnaserror+ /r:System.dll "/out:$OutputPath" (Join-Path $PSScriptRoot 'RequestEditorClose.cs')
if ($LASTEXITCODE -ne 0 -or !(Test-Path -LiteralPath $OutputPath -PathType Leaf)) { throw 'Editor close helper compilation failed.' }
