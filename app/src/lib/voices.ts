// Orders the speech voices for choosing one: the app's language first, then by language and name.
import type { VoiceOption } from "./api";

const primaryLanguage = (tag: string) => tag.split("-")[0].toLowerCase();

export function sortedVoices(voices: VoiceOption[], ownLanguage: string): VoiceOption[] {
  const own = primaryLanguage(ownLanguage);
  const rank = (voice: VoiceOption) => (primaryLanguage(voice.language) === own ? 0 : 1);
  return [...voices].sort(
    (a, b) => rank(a) - rank(b) || a.language.localeCompare(b.language) || a.name.localeCompare(b.name),
  );
}

/** Windows names already say the language ("Microsoft Zira - English (United States)"); piper's
 * are model file paths, shown as the file's stem ("en_GB-alba-medium"). */
export function voiceLabel(voice: VoiceOption): string {
  if (voice.name.includes("(")) return voice.name;
  const fileName = voice.name.split(/[/\\]/).pop() ?? voice.name;
  const stem = fileName.replace(/\.onnx$/i, "");
  return `${stem} (${voice.language})`;
}
