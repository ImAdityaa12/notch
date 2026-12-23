// How close a transcript is to what was said. Words and letters that differ
// only in how they are written ("four" and "4", "nahin" and "nahi") count as
// the same, since neither is a mistake.

const NUMBERS = { zero: "0", one: "1", two: "2", three: "3", four: "4", five: "5", six: "6", seven: "7", eight: "8", nine: "9", ten: "10", eleven: "11", twelve: "12" };
// Common Hindi words that people write in more than one way.
const SAME = {
  nahin: "nahi", nahee: "nahi", hun: "hoon", hu: "hoon", hoo: "hoon", yeh: "ye", yah: "ye", voh: "wo", woh: "wo", vah: "wo",
  mai: "main", mein: "main", me: "main", men: "main", kya: "kya", thik: "theek", tik: "theek", bohot: "bahut", bahot: "bahut",
  bohat: "bahut", par: "pe", pr: "pe", hain: "hai", he: "hai", raha: "raha", rha: "raha", rahe: "rahe", rhe: "rahe", mr: "mister",
  baki: "baaki", kam: "kaam", aj: "aaj", pahuch: "pahunch", pohoch: "pahunch", bola: "bola", jayegi: "jaayegi", jaegi: "jaayegi",
  tum: "tum", tumne: "tumne", dekhege: "dekhenge", ok: "okay",
};

export function words(text) {
  return text
    .toLowerCase()
    .normalize("NFKC")
    .replace(/[’']/g, "")
    // Keeps the vowel signs of Devanagari, which are marks and not letters.
    .replace(/[^\p{L}\p{M}\p{N}]+/gu, " ")
    .trim()
    .split(" ")
    .filter(Boolean)
    .map((w) => NUMBERS[w] ?? SAME[w] ?? w);
}

function distance(a, b) {
  let row = Array.from({ length: b.length + 1 }, (_, i) => i);
  for (let i = 1; i <= a.length; i++) {
    const next = [i];
    for (let j = 1; j <= b.length; j++) {
      next[j] = Math.min(row[j] + 1, next[j - 1] + 1, row[j - 1] + (a[i - 1] === b[j - 1] ? 0 : 1));
    }
    row = next;
  }
  return row[b.length];
}

/** Wrong words and letters, and how many there were to get right. */
export function compare(said, heard) {
  const a = words(said);
  const b = words(heard);
  const letters = [...a.join("")];
  return { wrong: distance(a, b), words: a.length, wrongLetters: distance(letters, [...b.join("")]), letters: letters.length };
}

/** "Latin", "Devanagari", "mixed", "other" or "none". */
export function script(text) {
  const latin = /\p{Script=Latin}/u.test(text);
  const hindi = /\p{Script=Devanagari}/u.test(text);
  if (latin && hindi) return "mixed";
  if (latin) return "Latin";
  if (hindi) return "Devanagari";
  return /\p{L}/u.test(text) ? "other" : "none";
}
