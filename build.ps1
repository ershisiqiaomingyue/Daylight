$ErrorActionPreference = 'Stop'
Push-Location $PSScriptRoot
try {
    cargo build --release --locked
    if ($LASTEXITCODE -ne 0) { throw 'Cargo build failed' }
    $exe = Get-Item 'target\release\daylight.exe'
    if ($exe.Length -ge 1000000) { throw "Size limit exceeded: $($exe.Length) bytes" }
    New-Item -ItemType Directory -Force -Path dist | Out-Null
    Copy-Item -LiteralPath $exe.FullName -Destination 'dist\Daylight.exe' -Force
    Get-Item 'dist\Daylight.exe' | Select-Object FullName,Length
} finally { Pop-Location }

