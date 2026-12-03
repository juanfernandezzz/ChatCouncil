# PART-044 (C6): genera marca\windows desde los SVG, sin redibujar nada. Herramienta: resvg 0.50.0 (Apache-2.0 OR MIT),
# no es dependencia de la app: cargo install resvg --version 0.50.0 --locked
param([string]$Resvg = 'resvg')
$ErrorActionPreference = 'Stop'
$salida = Join-Path $PSScriptRoot 'windows'
New-Item -ItemType Directory -Force $salida | Out-Null
$chico = Join-Path $PSScriptRoot 'chatcouncil-icono-chico.svg'
$normal = Join-Path $PSScriptRoot 'chatcouncil-icono.svg'

function Convert-Svg([string]$svg, [int]$lado, [string]$png) {
    & $Resvg -w $lado -h $lado $svg $png
    if ($LASTEXITCODE -ne 0) { throw "resvg fallo con $png" }
}

Convert-Svg $normal 256 (Join-Path $salida 'chatcouncil-256.png')
# WizardSmallImageFile: los lados por escala (100 a 250 %) de la ayuda de Inno Setup.
foreach ($l in 58, 77, 97, 116, 124, 143, 159) { Convert-Svg $normal $l (Join-Path $salida "asistente-$l.png") }

$lados = 16, 20, 24, 32, 40, 48, 64, 256
$imagenes = @()
foreach ($l in $lados) {
    $t = [IO.Path]::GetTempFileName()
    Convert-Svg $(if ($l -le 24) { $chico } else { $normal }) $l $t
    $imagenes += , [IO.File]::ReadAllBytes($t)
    Remove-Item -LiteralPath $t
}

# El .ico: cabecera, un directorio de 16 bytes por imagen y los PNG tal cual.
$ico = New-Object IO.MemoryStream
$w = New-Object IO.BinaryWriter($ico)
$w.Write([uint16]0); $w.Write([uint16]1); $w.Write([uint16]$lados.Count)
$desde = 6 + 16 * $lados.Count
for ($i = 0; $i -lt $lados.Count; $i++) {
    $b = [byte]($lados[$i] % 256)
    $w.Write($b); $w.Write($b); $w.Write([byte]0); $w.Write([byte]0)
    $w.Write([uint16]1); $w.Write([uint16]32); $w.Write([uint32]$imagenes[$i].Length); $w.Write([uint32]$desde)
    $desde += $imagenes[$i].Length
}
foreach ($img in $imagenes) { $w.Write([byte[]]$img) }
[IO.File]::WriteAllBytes((Join-Path $salida 'chatcouncil.ico'), $ico.ToArray())

# El .res con el mismo icono: link.exe lo toma directo (crates\app\build.rs), sin winresource ni rc.exe.
$res = New-Object IO.MemoryStream
$r = New-Object IO.BinaryWriter($res)
function Add-Recurso([int]$tipo, [int]$id, [int]$marcas, [byte[]]$datos) {
    $r.Write([uint32]$datos.Length); $r.Write([uint32]32)
    $r.Write([uint16]0xFFFF); $r.Write([uint16]$tipo); $r.Write([uint16]0xFFFF); $r.Write([uint16]$id)
    $r.Write([uint32]0); $r.Write([uint16]$marcas); $r.Write([uint16]0x0409)
    $r.Write([uint32]0); $r.Write([uint32]0)
    $r.Write($datos)
    while ($res.Length % 4) { $r.Write([byte]0) }
}
# La entrada vacia que abre todo .res.
$r.Write([uint32]0); $r.Write([uint32]32); $r.Write([uint16]0xFFFF); $r.Write([uint16]0); $r.Write([uint16]0xFFFF); $r.Write([uint16]0)
$r.Write((New-Object byte[] 16))
$grupo = New-Object IO.MemoryStream
$g = New-Object IO.BinaryWriter($grupo)
$g.Write([uint16]0); $g.Write([uint16]1); $g.Write([uint16]$lados.Count)
for ($i = 0; $i -lt $lados.Count; $i++) {
    Add-Recurso 3 ($i + 1) 0x1010 $imagenes[$i]
    $b = [byte]($lados[$i] % 256)
    $g.Write($b); $g.Write($b); $g.Write([byte]0); $g.Write([byte]0)
    $g.Write([uint16]1); $g.Write([uint16]32); $g.Write([uint32]$imagenes[$i].Length); $g.Write([uint16]($i + 1))
}
Add-Recurso 14 1 0x1030 $grupo.ToArray()
[IO.File]::WriteAllBytes((Join-Path $salida 'chatcouncil.res'), $res.ToArray())
