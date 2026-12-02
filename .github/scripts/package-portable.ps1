param(
    [Parameter(Mandatory)][ValidateSet('x64', 'arm64')][string]$Architecture,
    [Parameter(Mandatory)][string]$Executable,
    [Parameter(Mandatory)][string]$ArchivePath
)

$ErrorActionPreference = 'Stop'
$source = (Get-Item -LiteralPath $Executable).FullName
$outputPath = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($ArchivePath)
$bytes = [IO.File]::ReadAllBytes($source)
$machine = @{ x64 = 0x8664; arm64 = 0xaa64 }[$Architecture]
$pe = [BitConverter]::ToInt32($bytes, 60)
if ([BitConverter]::ToUInt32($bytes, $pe) -ne 0x4550 -or
    [BitConverter]::ToUInt16($bytes, $pe + 4) -ne $machine -or
    [BitConverter]::ToUInt16($bytes, $pe + 24 + 68) -ne 2) {
    throw "Expected a Windows $Architecture GUI executable: $source"
}
$zip = [IO.Compression.ZipFile]::Open($outputPath, [IO.Compression.ZipArchiveMode]::Create)
try {
    # Use a fixed ZIP timestamp so repeat packaging of the same EXE produces the same archive.
    $stamp = [DateTimeOffset]::new(2000, 1, 1, 0, 0, 0, [TimeSpan]::Zero)
    $exe = $zip.CreateEntry('todo.exe', [IO.Compression.CompressionLevel]::Optimal)
    $exe.LastWriteTime = $stamp
    $stream = $exe.Open()
    try { $stream.Write($bytes, 0, $bytes.Length) } finally { $stream.Dispose() }
    $marker = $zip.CreateEntry('.portable')
    $marker.LastWriteTime = $stamp
} finally {
    $zip.Dispose()
}

$hash = (Get-FileHash -LiteralPath $outputPath -Algorithm SHA256).Hash.ToLowerInvariant()
$name = [IO.Path]::GetFileName($outputPath)
[IO.File]::WriteAllText("$outputPath.sha256", "$hash  $name`n", [Text.Encoding]::ASCII)
