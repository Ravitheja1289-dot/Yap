Add-Type -AssemblyName System.Speech

# 1. Synthesize known phrase into a 16kHz WAV
$synth = New-Object System.Speech.Synthesis.SpeechSynthesizer
$wavPath = [System.IO.Path]::Combine([System.IO.Path]::GetTempPath(), "yap_test_speech.wav")
$synth.SetOutputToWaveFile($wavPath, (New-Object System.Speech.AudioFormat.SpeechAudioFormatInfo(16000, [System.Speech.AudioFormat.AudioBitsPerSample]::Sixteen, [System.Speech.AudioFormat.AudioChannel]::Mono)))
$synth.Speak("Testing Yap voice dictation on Windows.")
$synth.Dispose()

Write-Output "Synthesized test audio to: $wavPath"

# 2. Run YapTranscriber.exe on this WAV
$result = & scratch\YapTranscriber.exe $wavPath
Write-Output "TRANSCRIBED TEXT: '$result'"

# Clean up
if (Test-Path $wavPath) {
    Remove-Item $wavPath
}
