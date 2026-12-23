import assert from "node:assert/strict";
import test from "node:test";
import { compare, script, words } from "./score.mjs";

test("spelling and punctuation are not mistakes", () => {
  assert.equal(compare("Move it to four.", "move it to 4").wrong, 0);
  assert.equal(compare("Yeh theek nahi hai", "ye thik nahin hai!").wrong, 0);
  assert.equal(compare("Let's go", "lets go").wrong, 0);
});

test("wrong, missing and extra words count", () => {
  assert.equal(compare("one two three", "one too three").wrong, 1);
  assert.equal(compare("one two three", "one three").wrong, 1);
  assert.equal(compare("one", "one more word").wrong, 2);
  assert.equal(compare("one two", "").wrong, 2);
  assert.equal(compare("GitHub", "Git Hub").wrongLetters, 0);
});

test("the script of a transcript", () => {
  assert.equal(script("kal milte hain"), "Latin");
  assert.equal(script("कल मिलते हैं"), "Devanagari");
  assert.equal(script("कल meeting है"), "mixed");
  assert.equal(script("12."), "none");
  assert.deepEqual(words("कल मिलते हैं"), ["कल", "मिलते", "हैं"]);
});
