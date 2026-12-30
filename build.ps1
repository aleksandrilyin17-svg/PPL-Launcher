param(
    [switch]$NoBundle,
    [switch]$ThinPack,
    [switch]$SkipTests
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $MyInvocation.MyCommand.Path
$cargo = Join-Path $env:USERPROFILE '.cargo\bin\cargo.exe'
$rustc = Join-Path $env:USERPROFILE '.cargo\bin\rustc.exe'
$rustLld = Join-Path $env:USERPROFILE '.rustup\toolchains\stable-x86_64-pc-windows-gnu\lib\rustlib\x86_64-pc-windows-gnu\bin\rust-lld.exe'

if (-not (Test-Path $cargo)) { throw "Cargo not found: $cargo" }
if (-not (Test-Path $rustc)) { throw "rustc not found: $rustc" }
if (-not (Test-Path $rustLld)) { throw "rust-lld.exe not found: $rustLld" }

# ASCII target dir is mandatory because workspace path contains Cyrillic characters.
$targetDir = Join-Path $env:TEMP 'ppl_rust_target'
$binDir = Join-Path $targetDir 'bin'
New-Item -ItemType Directory -Force -Path $binDir | Out-Null

# Compile zero-dependency lld-link dlltool shim for x86_64-pc-windows-gnu raw-dylib crates.
$dlltoolExe = Join-Path $binDir 'dlltool.exe'
$dlltoolSrc = Join-Path $root 'tools\lld_dlltool.rs'
if (-not (Test-Path $dlltoolExe) -or ((Get-Item $dlltoolSrc).LastWriteTimeUtc -gt (Get-Item $dlltoolExe).LastWriteTimeUtc)) {
    Write-Output '[1/4] Building lld_dlltool shim...'
    & $rustc -O $dlltoolSrc -o $dlltoolExe
    if ($LASTEXITCODE -ne 0) { throw "Failed to compile tools\lld_dlltool.rs: $LASTEXITCODE" }
}

$prevPath = $env:PATH
$prevRustflags = $env:RUSTFLAGS
$prevDllPath = $env:PPL_CORE_DLL_PATH
$prevNoBundle = $env:PPL_NO_BUNDLE
$prevThinPack = $env:PPL_THIN_PACK

try {
    $env:PATH = "$binDir;$prevPath"

    Push-Location $root
    try {
        if (-not $SkipTests) {
            Write-Output '[2/4] Running Rust workspace tests (ppl_core_lib --features launcher)...'
            $env:RUSTFLAGS = "-C dlltool=$dlltoolExe"
            & $cargo test -p ppl_core_lib --features launcher --target x86_64-pc-windows-gnu --target-dir $targetDir
            if ($LASTEXITCODE -ne 0) { throw "Rust unit tests failed: $LASTEXITCODE" }
        }

        Write-Output '[3/4] Building pure-std ppl_core.dll (release, for Java 25 Horizon FFM agent)...'
        $env:RUSTFLAGS = ''
        & $cargo build --release -p ppl_core_dll --target x86_64-pc-windows-gnu --target-dir $targetDir
        if ($LASTEXITCODE -ne 0) { throw "ppl_core_dll build failed: $LASTEXITCODE" }

        $rustDll = Join-Path $targetDir 'x86_64-pc-windows-gnu\release\ppl_core.dll'
        if (-not (Test-Path $rustDll)) { throw "Missing built DLL: $rustDll" }

        Write-Output '[4/4] Building 100% Native Rust PPL-Launcher.exe (winit + wgpu + egui + COFF .rsrc)...'
        $env:RUSTFLAGS = "-C dlltool=$dlltoolExe"
        $env:PPL_CORE_DLL_PATH = $rustDll
        $env:PPL_NO_BUNDLE = if ($NoBundle) { '1' } else { '0' }
        $env:PPL_THIN_PACK = if ($ThinPack) { '1' } else { '0' }

        & $cargo rustc --release -p ppl_launcher --bin PPL-Launcher --target x86_64-pc-windows-gnu --target-dir $targetDir -- -C linker-flavor=ld.lld -C "linker=$rustLld"
        if ($LASTEXITCODE -ne 0) { throw "PPL-Launcher.exe build failed: $LASTEXITCODE" }

        $builtExe = Join-Path $targetDir 'x86_64-pc-windows-gnu\release\PPL-Launcher.exe'
        if (-not (Test-Path $builtExe)) { throw "Missing built EXE: $builtExe" }

        $outExe = Join-Path $root 'PPL-Launcher.exe'
        $tmpExe = Join-Path $root ("PPL-Launcher.exe.tmp." + [Guid]::NewGuid().ToString('N'))
        Copy-Item -Path $builtExe -Destination $tmpExe -Force
        Move-Item -Path $tmpExe -Destination $outExe -Force

        $fi = Get-Item $outExe
        $sizeMb = [math]::Round($fi.Length / 1MB, 2)
        $sha = (Get-FileHash -Algorithm SHA256 -Path $outExe).Hash.ToLowerInvariant()
        Write-Output "Built OK: $outExe ($sizeMb MB / $($fi.Length) B)"
        Write-Output "SHA-256:  $sha"
    }
    finally {
        Pop-Location
    }
}
finally {
    $env:PATH = $prevPath
    $env:RUSTFLAGS = $prevRustflags
    $env:PPL_CORE_DLL_PATH = $prevDllPath
    $env:PPL_NO_BUNDLE = $prevNoBundle
    $env:PPL_THIN_PACK = $prevThinPack
}
