Add-Type -AssemblyName System.Speech

$synth = New-Object System.Speech.Synthesis.SpeechSynthesizer
$wavPath = [System.IO.Path]::Combine([System.IO.Path]::GetTempPath(), "yap_test_phrase2.wav")
$synth.SetOutputToWaveFile($wavPath, (New-Object System.Speech.AudioFormat.SpeechAudioFormatInfo(16000, [System.Speech.AudioFormat.AudioBitsPerSample]::Sixteen, [System.Speech.AudioFormat.AudioChannel]::Mono)))
$synth.Speak("Hello world this is my real voice dictation")
$synth.Dispose()

$result = & scratch\YapTranscriber.exe $wavPath
Write-Output "TRANSCRIBED TEXT: '$result'"

if (Test-Path $wavPath) {
    Remove-Item $wavPath
}
