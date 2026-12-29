param(
    [switch]$NoBundle,
    [switch]$SkipRustBuild
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $MyInvocation.MyCommand.Path
$fw = 'C:\Windows\Microsoft.NET\Framework64\v4.0.30319'
$wpf = "$fw\WPF"
$csc = "$fw\csc.exe"
$outExe = Join-Path $root 'PPL-Launcher.exe'
$tmpExe = Join-Path $root 'PPL-Launcher.new.exe'
$ico = Join-Path $root 'assets\ppl.ico'
$manifest = Join-Path $root 'assets\app.manifest'
$logoPng = Join-Path $root 'assets\pepe_mark_64.png'
$horizonAgentJar = Join-Path $root 'assets\ppl_rust_agent.jar'
$mrpack = Join-Path $root 'pack\PPL-26.3-fabric.mrpack'
$rustDir = Join-Path $root 'rust_core'
$rustTargetDir = Join-Path $env:TEMP 'ppl_rust_target'
$rustDll = Join-Path $rustTargetDir 'x86_64-pc-windows-gnu\release\ppl_core.dll'
$bundleZip = Join-Path $env:TEMP ('ppl_launcher_bundle_' + [Guid]::NewGuid().ToString('N') + '.zip')

$refs = @(
    "$wpf\PresentationFramework.dll",
    "$wpf\PresentationCore.dll",
    "$wpf\WindowsBase.dll",
    "$fw\System.Xaml.dll",
    "$fw\System.Net.Http.dll",
    "$fw\System.Web.Extensions.dll",
    "$fw\System.IO.Compression.dll",
    "$fw\System.IO.Compression.FileSystem.dll",
    "$fw\System.Security.dll",
    "$fw\System.Drawing.dll",
    "$fw\System.Windows.Forms.dll"
)

try {
    if (-not $SkipRustBuild -and (Test-Path (Join-Path $rustDir 'Cargo.toml'))) {
        $cargo = Get-Command cargo -ErrorAction SilentlyContinue
        $cargoExe = if ($cargo) { $cargo.Source } else { Join-Path $env:USERPROFILE '.cargo\bin\cargo.exe' }
        if (Test-Path $cargoExe) {
            Push-Location $rustDir
            try {
                & $cargoExe build --release --target x86_64-pc-windows-gnu --target-dir $rustTargetDir
                if ($LASTEXITCODE -ne 0) { throw "Rust build failed: $LASTEXITCODE" }
            }
            finally {
                Pop-Location
            }
        }
    }

    $srcs = Get-ChildItem (Join-Path $root 'src') -Filter '*.cs' | ForEach-Object { $_.FullName }
    $argsList = @('/nologo', '/warn:4', '/target:winexe', '/platform:x64', '/optimize+', "/out:$tmpExe", "/win32icon:$ico")
    if (Test-Path $manifest) {
        $argsList += "/win32manifest:$manifest"
    }
    foreach ($r in $refs) { $argsList += "/r:$r" }

    if (Test-Path $logoPng) {
        $argsList += "/resource:$logoPng,PplLauncher.logo.png"
    }

    if (Test-Path $rustDll) {
        $argsList += "/resource:$rustDll,PplLauncher.ppl_core.dll"
    }

    if (Test-Path $horizonAgentJar) {
        $argsList += "/resource:$horizonAgentJar,PplLauncher.ppl_rust_agent.jar"
    }

    if (-not $NoBundle) {
        Add-Type -AssemblyName System.IO.Compression
        Add-Type -AssemblyName System.IO.Compression.FileSystem

        $zip = [System.IO.Compression.ZipFile]::Open($bundleZip, [System.IO.Compression.ZipArchiveMode]::Create)
        try {
            foreach ($folder in @('assets', 'models')) {
                $base = Join-Path $root $folder
                if (Test-Path $base) {
                    foreach ($f in Get-ChildItem $base -Recurse -File) {
                        if ($f.Name -ieq 'potop.wav' -or $f.Name -ieq 'potop.mp4' -or $f.Name -ieq 'potop_cover.png' -or $f.Name -ieq 'app.manifest' -or $f.Name -ieq 'ppl_rust_agent.jar') { continue }
                        $rel = $f.FullName.Substring($root.Length + 1).Replace('\', '/')
                        [System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip, $f.FullName, $rel, [System.IO.Compression.CompressionLevel]::Optimal) | Out-Null
                    }
                }
            }
        }
        finally {
            $zip.Dispose()
        }

        $argsList += "/resource:$bundleZip,PplLauncher.bundle.zip"
        if (Test-Path $mrpack) {
            $argsList += "/resource:$mrpack,PplLauncher.pack.mrpack"
        }
    }

    $argsList += $srcs

    Remove-Item $tmpExe -ErrorAction SilentlyContinue
    & $csc @argsList
    if ($LASTEXITCODE -ne 0) { throw "Build failed: $LASTEXITCODE" }

    Move-Item -Path $tmpExe -Destination $outExe -Force
    $sizeMb = [math]::Round((Get-Item $outExe).Length / 1MB, 2)
    Write-Output "Built OK: $outExe ($sizeMb MB / $((Get-Item $outExe).Length) B)"
}
finally {
    Remove-Item $bundleZip -ErrorAction SilentlyContinue
    Remove-Item $tmpExe -ErrorAction SilentlyContinue
}
