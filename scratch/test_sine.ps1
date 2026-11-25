# Write 1-second 350Hz sine wave WAV
$ms = New-Object System.IO.MemoryStream
$w = New-Object System.IO.BinaryWriter($ms)
$samples = 16000
$w.Write([System.Text.Encoding]::ASCII.GetBytes('RIFF'))
$w.Write([int](36 + $samples * 2))
$w.Write([System.Text.Encoding]::ASCII.GetBytes('WAVE'))
$w.Write([System.Text.Encoding]::ASCII.GetBytes('fmt '))
$w.Write([int]16)
$w.Write([int16]1) # PCM
$w.Write([int16]1) # Mono
$w.Write([int]16000) # Sample rate
$w.Write([int]32000) # Byte rate
$w.Write([int16]2) # Block align
$w.Write([int16]16) # Bits per sample
$w.Write([System.Text.Encoding]::ASCII.GetBytes('data'))
$w.Write([int]($samples * 2))

for ($i = 0; $i -lt $samples; $i++) {
    $t = $i / 16000.0
    $val = [int16]([Math]::Sin(2 * [Math]::PI * 350.0 * $t) * 16000)
    $w.Write($val)
}

$path = [System.IO.Path]::Combine([System.IO.Path]::GetTempPath(), "test_sine.wav")
[System.IO.File]::WriteAllBytes($path, $ms.ToArray())

$res = & scratch\YapTranscriber.exe $path
Write-Output "Result on pure sine wave: '$res'"

Remove-Item $path
