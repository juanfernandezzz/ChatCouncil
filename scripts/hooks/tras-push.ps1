# D97 (PART-062 AC9): después de un git push que funcionó, espera la corrida del CI de ese commit y, si falla,
# devuelve con exit 2 un resumen corto (las anotaciones o las primeras líneas con «error»), nunca el log completo.
# al-cerrar.ps1 lo llama con -Corrida para la última corrida de la rama.
param([string]$Corrida, [switch]$SinEsperar)
$ErrorActionPreference = 'Continue'
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
$raiz = if ($env:CLAUDE_PROJECT_DIR) { $env:CLAUDE_PROJECT_DIR } else { Split-Path (Split-Path $PSScriptRoot) }
Set-Location $raiz

if (-not $Corrida) {
    $entrada = [Console]::In.ReadToEnd() | ConvertFrom-Json
    # El "if" de settings.json es best-effort: aquí se confirma que fue un git push.
    if ($entrada.tool_input.command -notmatch '(^|[;&|(]\s*)git\s+push\b') { exit 0 }
    # ci.yml corre en push solo en main; fuera de main, sin un PR abierto no hay corrida que esperar.
    $rama = git branch --show-current
    if ($rama -ne 'main' -and -not (gh pr list --head $rama --state open --json number --jq '.[0].number // empty')) { exit 0 }
    $sha = (git rev-parse HEAD).Trim()
    for ($i = 0; $i -lt 12 -and -not $Corrida; $i++) {
        $Corrida = gh run list --commit $sha --workflow ci --limit 1 --json databaseId --jq '.[0].databaseId // empty'
        if (-not $Corrida) { Start-Sleep -Seconds 10 }
    }
    if (-not $Corrida) {
        [Console]::Error.WriteLine("No apareció una corrida del CI para $sha en 2 minutos.")
        exit 2
    }
}

if (-not $SinEsperar) { gh run watch $Corrida --exit-status --interval 30 *> $null }
$run = gh run view $Corrida --json status,conclusion,url,jobs | ConvertFrom-Json
if ($run.conclusion -eq 'success') { exit 0 }

$lineas = @()
if ($run.status -ne 'completed') {
    $lineas += "La corrida $Corrida sigue corriendo: $($run.url)"
} else {
    $lineas += "CI $($run.conclusion): $($run.url)"
    foreach ($j in @($run.jobs | Where-Object { $_.conclusion -eq 'failure' })) {
        $anotaciones = gh api "repos/{owner}/{repo}/check-runs/$($j.databaseId)/annotations" | ConvertFrom-Json
        foreach ($a in @($anotaciones)) {
            # La anotación genérica del paso que falló no dice nada que no diga el resto.
            if ($a.message -like 'Process completed with exit code*') { continue }
            $lineas += "$($j.name) · $($a.path):$($a.start_line) $(($a.message -split "`n")[0])"
        }
    }
    if ($lineas.Count -eq 1) {
        $lineas += gh run view $Corrida --log-failed 2>$null |
            Select-String -Pattern '\berror\b' |
            Where-Object { $_.Line -notmatch 'Process completed with exit code' } |
            Select-Object -First 19 |
            ForEach-Object { (($_.Line -split "`t")[-1]) -replace '^\S+Z ', '' }
    }
}
$texto = ($lineas | Select-Object -First 20) -join "`n"
if ($texto.Length -gt 2000) { $texto = $texto.Substring(0, 2000) }
[Console]::Error.WriteLine($texto)
exit 2
