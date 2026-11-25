Add-Type -AssemblyName System.Speech

function Transcribe-Wav([string]$wavPath) {
    $engine = New-Object System.Speech.Recognition.SpeechRecognitionEngine
    $grammar = New-Object System.Speech.Recognition.DictationGrammar
    $engine.LoadGrammar($grammar)
    $engine.SetInputToWaveFile($wavPath)
    $result = $engine.Recognize([TimeSpan]::FromSeconds(30))
    if ($result) {
        return $result.Text
    }
    return ""
}

Write-Output "Transcribe function defined."
