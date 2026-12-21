# D95 (PART-061): los mismos gates en local y en el CI. El CI confirma lo que ya pasó en local.
#   -Nivel rapido              fmt, clippy (--all-targets) y cargo test
#   -Nivel interfaz            compila la app en debug y corre autoprueba, pruebainterfaz (fases 1 a 3) y pruebaronda
#   -Nivel ronda -Exe <ruta>   solo pruebaronda con ese binario (el release del CI)
# Para en el primer paso que falla y sale con su código. Corre en Windows PowerShell 5.1 y en pwsh.
param(
    [Parameter(Mandatory = $true)][ValidateSet('rapido', 'interfaz', 'ronda')][string]$Nivel,
    [string]$Exe
)
$ErrorActionPreference = 'Continue'
$raiz = Split-Path -Parent $PSScriptRoot
Set-Location $raiz

if ($env:GITHUB_ACTIONS -eq 'true') {
    $salidas = $env:RUNNER_TEMP
} else {
    # ADR-0002: se compila desde la unión, nunca desde la ruta con «á».
    if (-not $raiz.StartsWith('C:\cc-repo', [StringComparison]::OrdinalIgnoreCase)) {
        Write-Host "gates: corre desde C:\cc-repo (ADR-0002), no desde $raiz"
        exit 2
    }
    if (-not $env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR = 'C:\cc-target\target' }
    $salidas = Join-Path 'C:\cc-target\gates' (Get-Date -Format 'yyyyMMdd-HHmmss')
    New-Item -ItemType Directory $salidas -Force | Out-Null
    if ($Nivel -ne 'rapido') { Write-Host 'gates: pruebaronda va a mover el ratón unos minutos' }
}
$target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $raiz 'target' }
Write-Host "gates: nivel $Nivel; salidas en $salidas; compilación en $target"

function Paso([string]$nombre, [scriptblock]$cuerpo) {
    Write-Host "== $nombre"
    $reloj = [Diagnostics.Stopwatch]::StartNew()
    $global:LASTEXITCODE = 0
    & $cuerpo
    $codigo = $global:LASTEXITCODE
    Write-Host ("== {0}: código {1} en {2:N1} s" -f $nombre, $codigo, $reloj.Elapsed.TotalSeconds)
    if ($codigo -ne 0) { exit $codigo }
}

# Corre la app con sus argumentos y espera hasta el techo; muestra su salida y deja su código en LASTEXITCODE.
function App([string]$exe, [string[]]$argumentos, [string]$salida, [int]$minutos, [string]$cual) {
    $p = Start-Process $exe -ArgumentList $argumentos -PassThru
    if (-not $p.WaitForExit($minutos * 60000)) {
        $p.Kill()
        Write-Host "No terminó en $minutos min: se cortó."
        $global:LASTEXITCODE = 1
        return
    }
    if (Test-Path $salida) { Get-Content $salida -Encoding UTF8 } else { "No se escribió $salida" }
    "Código de salida$($cual): $($p.ExitCode)"
    $global:LASTEXITCODE = $p.ExitCode
}

# PRU-012, PRU-013 y PRU-016: la Ronda con páginas locales, hasta el fin de la investigación.
function Ronda([string]$exe) {
    Paso 'pruebaronda' {
        $datos = Join-Path $salidas 'pruebaronda'
        New-Item -ItemType Directory $datos | Out-Null
        $salida = Join-Path $salidas 'pruebaronda.txt'
        App $exe @('-pruebaronda', $salida, '-datos', $datos) $salida 10 ''
    }
}

$reloj = [Diagnostics.Stopwatch]::StartNew()
switch ($Nivel) {
    'rapido' {
        Paso 'cargo fmt --all --check' { cargo fmt --all --check }
        Paso 'cargo clippy --workspace --all-targets -- -D warnings' { cargo clippy --workspace --all-targets -- -D warnings }
        Paso 'cargo test --workspace' { cargo test --workspace }
    }
    'interfaz' {
        $exe = Join-Path $target 'debug\ChatCouncil.exe'
        Paso 'cargo build -p app' { cargo build -p app }
        # PRU-001: la app compilada se prueba sola sobre una carpeta temporal; el paso falla si no sale con 0.
        Paso 'autoprueba' {
            $salida = Join-Path $salidas 'autoprueba.txt'
            App $exe @('-autoprueba', $salida) $salida 5 ''
        }
        # PRU-T19: las tres fases de la interfaz, en arranques distintos sobre la misma carpeta temporal.
        Paso 'pruebainterfaz' {
            $datos = Join-Path $salidas 'pruebainterfaz'
            New-Item -ItemType Directory $datos | Out-Null
            foreach ($fase in 1, 2, 3) {
                $salida = Join-Path $salidas "pruebainterfaz-$fase.txt"
                App $exe @('-pruebainterfaz', $salida, '-datos', $datos, '-fase', "$fase") $salida 10 " de la fase $fase"
                if ($global:LASTEXITCODE -ne 0) { return }
            }
        }
        Ronda $exe
    }
    'ronda' {
        if (-not $Exe) { Write-Host 'gates: -Nivel ronda pide -Exe <ruta del binario>'; exit 2 }
        Ronda (Resolve-Path $Exe).Path
    }
}
Write-Host ("gates: nivel {0} en verde en {1:N1} min" -f $Nivel, $reloj.Elapsed.TotalMinutes)
