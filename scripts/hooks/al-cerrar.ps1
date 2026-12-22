# D97 (PART-062 AC9): al cerrar, la última corrida del commit subido de la rama tiene que estar en verde. Si sigue
# corriendo la espera; si falló devuelve el resumen de tras-push.ps1 con exit 2. Con stop_hook_active ya no bloquea:
# solo muestra el resumen.
$ErrorActionPreference = 'Continue'
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
$raiz = if ($env:CLAUDE_PROJECT_DIR) { $env:CLAUDE_PROJECT_DIR } else { Split-Path (Split-Path $PSScriptRoot) }
Set-Location $raiz
$entrada = [Console]::In.ReadToEnd() | ConvertFrom-Json

$sha = git rev-parse '@{u}' 2>$null
if (-not $sha) { exit 0 }
$corrida = gh run list --commit $sha.Trim() --workflow ci --limit 1 --json databaseId --jq '.[0].databaseId // empty'
if (-not $corrida) { exit 0 }

$tras = @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', (Join-Path $PSScriptRoot 'tras-push.ps1'), '-Corrida', $corrida)
if ($entrada.stop_hook_active) { $tras += '-SinEsperar' }
# ToString deja solo el texto de cada línea de stderr, sin el formato de error de PowerShell.
$resumen = (& powershell.exe @tras 2>&1 | ForEach-Object { $_.ToString() }) -join "`n"
if ($LASTEXITCODE -ne 2) { exit 0 }
if ($entrada.stop_hook_active) {
    @{ systemMessage = $resumen } | ConvertTo-Json -Compress
    exit 0
}
[Console]::Error.WriteLine($resumen)
exit 2
