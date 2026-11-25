using System;
using System.IO;
using System.Speech.AudioFormat;
using System.Speech.Recognition;

namespace Yap
{
    class Program
    {
        static void Main(string[] args)
        {
            if (args.Length == 0)
            {
                Console.WriteLine("");
                return;
            }

            string wavPath = args[0];
            if (!File.Exists(wavPath))
            {
                Console.WriteLine("");
                return;
            }

            try
            {
                using (var recognizer = new SpeechRecognitionEngine())
                {
                    recognizer.LoadGrammar(new DictationGrammar());
                    recognizer.SetInputToWaveFile(wavPath);
                    RecognitionResult result = recognizer.Recognize(TimeSpan.FromSeconds(30));
                    if (result != null && !string.IsNullOrWhiteSpace(result.Text))
                    {
                        Console.WriteLine(result.Text);
                    }
                    else
                    {
                        Console.WriteLine("");
                    }
                }
            }
            catch (Exception ex)
            {
                Console.Error.WriteLine(ex.Message);
            }
        }
    }
}
