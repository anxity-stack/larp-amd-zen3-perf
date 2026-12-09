# Profile-guided (PGO) build of larp for your own PC, in three stages, run from this
# repository's tools\zen3-perf folder:
#   pgo.ps1 -Stage train -Package <larp-amd package folder>
#       builds the training larp.exe and installs it into the package's bin folder (backs up the current one)
#   (play 10-15 minutes: city, countryside, driving, walking; then quit as usual)
#   pgo.ps1 -Stage merge -Package <...>   turns the recorded counts into one profile
#   pgo.ps1 -Stage build -Package <...>   builds the optimized larp.exe from it and installs it
#   pgo.ps1 -Stage restore -Package <...> puts the backed-up larp.exe back
# -Work: where builds and the profile go (several GB; default: target\pgo in this repository).
# -Cpu: the compiler's target CPU (default znver3, AMD Zen 3 or newer; "native" for this PC).
param(
    [Parameter(Mandatory)][ValidateSet('train', 'merge', 'build', 'restore')][string]$Stage,
    [Parameter(Mandatory)][string]$Package,
    [string]$Work,
    [string]$Cpu = 'znver3'
)
$ErrorActionPreference = 'Stop'

$src     = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$bin     = Join-Path (Resolve-Path $Package).Path 'bin'
if (-not (Test-Path (Join-Path $bin 'larp.exe'))) { throw "No bin\larp.exe in ${Package}: give the larp-amd package folder." }
$work    = if ($Work) { $Work } else { Join-Path $src 'target\pgo' }
$raw     = Join-Path $bin 'pgo-raw'         # where the training build writes (pgo.rs default)
$profile = Join-Path $work 'larp.profdata'
$backup  = Join-Path $work 'larp.exe.before-pgo'
$flags   = "-C target-cpu=$Cpu"
# An explicit target: RUSTFLAGS then reach only larp's code, not build scripts and
# proc-macros (whose probes break under -Cprofile-generate, e.g. thiserror's).
$target  = 'x86_64-pc-windows-msvc'

function Install-Exe([string]$exe) {
    if (Get-Process larp -ErrorAction SilentlyContinue) { throw 'The game is running: quit it first.' }
    Copy-Item $exe (Join-Path $bin 'larp.exe') -Force
    $pdb = [IO.Path]::ChangeExtension($exe, 'pdb')
    if (Test-Path $pdb) { Copy-Item $pdb (Join-Path $bin 'larp.pdb') -Force }
    Write-Host "Installed $exe"
}

New-Item -ItemType Directory -Force $work | Out-Null
Push-Location $src
try {
    switch ($Stage) {
        'train' {
            if (-not (Test-Path $backup)) {
                Copy-Item (Join-Path $bin 'larp.exe') $backup
                if (Test-Path (Join-Path $bin 'larp.pdb')) { Copy-Item (Join-Path $bin 'larp.pdb') ([IO.Path]::ChangeExtension($backup, 'pdb')) }
                Write-Host "Backed up the current larp.exe to $backup"
            }
            if (Test-Path $raw) { Remove-Item $raw -Recurse -Force }   # a fresh profile for this source
            $env:RUSTFLAGS = "$flags -Cprofile-generate=$raw"
            cargo build --profile zen3 -p larp --features pgo --target $target --target-dir "$work\target-train"
            if ($LASTEXITCODE) { throw 'Training build failed.' }
            Install-Exe "$work\target-train\$target\zen3\larp.exe"
            Write-Host ''
            Write-Host 'Now play 15-20 minutes as usual (it runs slower: that is expected), covering city, countryside,'
            Write-Host 'driving and walking. Only play is kept: the log says "pgo: 30 s of play kept" for each stretch'
            Write-Host '(aim for 20 or more). Then quit and run: pgo.ps1 -Stage merge -Package <same folder>'
        }
        'merge' {
            $files = Get-ChildItem $raw -Filter *.profraw -ErrorAction SilentlyContinue
            if (-not $files) { throw "No profile in ${raw}: play with the training build first (at least a minute)." }
            rustup component add llvm-tools | Out-Null
            $sysroot = (rustc --print sysroot).Trim()
            $profdata = Get-ChildItem $sysroot -Recurse -Filter llvm-profdata.exe | Select-Object -First 1 -ExpandProperty FullName
            if (-not $profdata) { throw 'llvm-profdata not found after installing llvm-tools.' }
            if (Test-Path $profile) { Copy-Item $profile "$profile.prev" -Force; Write-Host "Kept the previous profile as $profile.prev" }
            & $profdata merge -o $profile $files.FullName
            if ($LASTEXITCODE) { throw 'Merging failed.' }
            Write-Host ("Profile: {0} ({1:N1} MB from {2} file(s)). Next: pgo.ps1 -Stage build -Package <same folder>" -f $profile, ((Get-Item $profile).Length / 1MB), $files.Count)
        }
        'build' {
            if (-not (Test-Path $profile)) { throw 'No profile yet: run -Stage merge first.' }
            $env:RUSTFLAGS = "$flags -Cprofile-use=$profile"
            cargo build --profile zen3 -p larp --target $target --target-dir "$work\target-pgo"
            if ($LASTEXITCODE) { throw 'Optimized build failed.' }
            Install-Exe "$work\target-pgo\$target\zen3\larp.exe"
            Write-Host 'Done: the PGO build is installed. Play the same route and compare with live-perf.ps1.'
        }
        'restore' {
            if (-not (Test-Path $backup)) { throw "No backup at $backup." }
            Install-Exe $backup
        }
    }
} finally {
    Pop-Location
    Remove-Item Env:RUSTFLAGS -ErrorAction SilentlyContinue
}
