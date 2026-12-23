// The voice test: record about twenty sentences, then see which speech model
// gets them right. Everything stays on this PC. Start it with start.cmd, or:
//
//   node server.mjs             the page, in the browser
//   node server.mjs --compare   compare the recordings again, in the terminal
//   --folder <path>             keep the recordings somewhere else
//
// The page is served on 127.0.0.1 only, behind a random address, so no other
// web page can reach it. Needs nothing but Node.

import { spawn } from "node:child_process";
import { randomBytes } from "node:crypto";
import { existsSync } from "node:fs";
import { mkdir, readdir, readFile, rm, writeFile } from "node:fs/promises";
import http from "node:http";
import net from "node:net";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { compare, script } from "./score.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));
const dictation = path.join(process.env.LOCALAPPDATA ?? "", "dev.imadityaa12.notch", "dictation");
const args = process.argv.slice(2);
const folder = args.includes("--folder") ? path.resolve(args[args.indexOf("--folder") + 1]) : path.join(dictation, "voice-test");
const engineFolder = path.join(dictation, "engine");
const modelsFolder = path.join(dictation, "models");
const clips = JSON.parse(await readFile(path.join(here, "clips.json"), "utf8"));

/** Languages worth trying with a model. Another model gets the first two. */
const LANGUAGES = { "ggml-large-v3-turbo-q5_0.bin": ["auto", "en", "hi"] };
const NAMES = { "ggml-large-v3-turbo-q5_0.bin": "Whisper turbo", "ggml-hindi2hinglish-apex-q5_0.bin": "Hinglish model" };

const wav = (id) => path.join(folder, `${id}.wav`);
const known = (id) => clips.some((c) => c.id === id);

async function readJson(name, otherwise) {
  try {
    return JSON.parse(await readFile(path.join(folder, name), "utf8"));
  } catch {
    return otherwise;
  }
}

/** The clips, with the words really said when they were changed. */
async function state() {
  const said = await readJson("said.json", {});
  return {
    folder,
    clips: clips.map((c) => ({ ...c, said: said[c.id] ?? c.text, recorded: existsSync(wav(c.id)) })),
    results: await readJson("results.json", null),
  };
}

// ---- the engine ----

let engine = null;

function stopEngine() {
  engine?.kill();
  engine = null;
}

function freePort() {
  return new Promise((resolve, reject) => {
    const s = net.createServer().once("error", reject);
    s.listen(0, "127.0.0.1", () => {
      const { port } = s.address();
      s.close(() => resolve(port));
    });
  });
}

async function startEngine(model) {
  stopEngine();
  const program = path.join(engineFolder, "whisper-server.exe");
  if (!existsSync(program)) throw new Error(`The speech engine is not in ${engineFolder}`);
  const port = await freePort();
  const secret = randomBytes(24).toString("hex");
  const child = spawn(
    program,
    ["-m", path.join("..", "models", model), "--host", "127.0.0.1", "--port", String(port), "--request-path", `/${secret}`],
    { cwd: engineFolder, stdio: "ignore", windowsHide: true },
  );
  engine = child;
  const address = `http://127.0.0.1:${port}/${secret}`;
  for (let i = 0; i < 400; i++) {
    if (child.exitCode !== null) break;
    try {
      const r = await fetch(`${address}/health`);
      if (r.ok) return address;
    } catch {
      // Not listening yet.
    }
    await new Promise((r) => setTimeout(r, 100));
  }
  throw new Error("The speech engine did not start");
}

async function transcribe(address, sound, language) {
  const form = new FormData();
  form.set("file", new Blob([sound], { type: "audio/wav" }), "clip.wav");
  form.set("response_format", "json");
  form.set("no_timestamps", "true"); // as Notch does, see local.rs
  form.set("language", language);
  const started = performance.now();
  const r = await fetch(`${address}/inference`, { method: "POST", body: form, signal: AbortSignal.timeout(60_000) });
  const { text = "" } = await r.json();
  return { text: text.replace(/\s+/g, " ").trim().replace(/^nan$/, ""), ms: Math.round(performance.now() - started) };
}

/** Run every recording through every model and language. */
async function compareAll(progress) {
  const recorded = (await state()).clips.filter((c) => c.recorded);
  if (!recorded.length) throw new Error("Record a sentence first");
  const models = (await readdir(modelsFolder).catch(() => [])).filter((f) => f.endsWith(".bin")).sort();
  if (!models.length) throw new Error(`There is no speech model in ${modelsFolder}`);
  const settings = models.flatMap((model) => (LANGUAGES[model] ?? ["auto", "en"]).map((language) => ({ model, language })));
  const total = settings.length * recorded.length;
  let done = 0;
  const rows = [];
  try {
    for (const model of models) {
      progress({ done, total, now: NAMES[model] ?? model });
      const address = await startEngine(model);
      for (const { language } of settings.filter((s) => s.model === model)) {
        // The first answer is slower than the rest: leave it out.
        await transcribe(address, await readFile(wav(recorded[0].id)), language);
        const answers = {};
        for (const clip of recorded) {
          const { text, ms } = await transcribe(address, await readFile(wav(clip.id)), language);
          answers[clip.id] = { text, ms, script: script(text), ...compare(clip.said, text) };
          progress({ done: ++done, total, now: NAMES[model] ?? model });
        }
        rows.push({ model, name: NAMES[model] ?? model, language, answers });
      }
    }
  } finally {
    stopEngine();
  }
  const results = {
    when: new Date().toISOString(),
    clips: recorded.map(({ id, group, said }) => ({ id, group, said })),
    rows: rows.map((r) => ({ ...r, summary: summarize(recorded, r.answers) })),
  };
  await writeFile(path.join(folder, "results.json"), JSON.stringify(results, null, 1));
  return results;
}

/** Share of words right by kind of sentence, the middle time, the scripts. */
function summarize(recorded, answers) {
  const right = (list) => {
    const wrong = list.reduce((n, c) => n + answers[c.id].wrong, 0);
    const words = list.reduce((n, c) => n + answers[c.id].words, 0);
    return Math.max(0, Math.round(100 * (1 - wrong / Math.max(1, words))));
  };
  const letters = recorded.reduce((n, c) => n + answers[c.id].letters, 0);
  const wrongLetters = recorded.reduce((n, c) => n + answers[c.id].wrongLetters, 0);
  const times = recorded.map((c) => answers[c.id].ms).sort((a, b) => a - b);
  const scripts = {};
  for (const c of recorded) scripts[answers[c.id].script] = (scripts[answers[c.id].script] ?? 0) + 1;
  return {
    words: right(recorded),
    letters: Math.max(0, Math.round(100 * (1 - wrongLetters / Math.max(1, letters)))),
    groups: Object.fromEntries([...new Set(recorded.map((c) => c.group))].map((g) => [g, right(recorded.filter((c) => c.group === g))])),
    ms: times[Math.floor(times.length / 2)],
    scripts,
  };
}

process.on("exit", stopEngine);
for (const signal of ["SIGINT", "SIGTERM", "SIGHUP"]) process.on(signal, () => process.exit(0));

await mkdir(folder, { recursive: true });

if (args.includes("--compare")) {
  const { rows } = await compareAll(({ done, total }) => process.stderr.isTTY && process.stderr.write(`\r${done} of ${total}  `));
  process.stderr.write("\n");
  console.table(
    rows.map(({ name, language, summary: s }) => ({ model: name, language, "words %": s.words, "letters %": s.letters, ...s.groups, ms: s.ms, script: JSON.stringify(s.scripts) })),
  );
  process.exit(0);
}

// ---- the page ----

const secret = randomBytes(16).toString("hex");
const FILES = { "": ["index.html", "text/html; charset=utf-8"], "recorder.js": ["recorder.js", "text/javascript"] };
let comparing = null;

async function body(request, limit) {
  const parts = [];
  let size = 0;
  for await (const part of request) {
    size += part.length;
    if (size > limit) throw new Error("Too large");
    parts.push(part);
  }
  return Buffer.concat(parts);
}

const server = http.createServer(async (request, response) => {
  const reply = (code, content, type = "application/json") => {
    response.writeHead(code, { "content-type": type, "cache-control": "no-store", "referrer-policy": "no-referrer", "x-content-type-options": "nosniff" });
    response.end(type === "application/json" ? JSON.stringify(content) : content);
  };
  try {
    const [, key, what = "", id = ""] = new URL(request.url, "http://x").pathname.split("/");
    if (key !== secret) return reply(404, "Not found", "text/plain");
    const route = `${request.method} ${what}`;
    if (request.method === "GET" && FILES[what]) {
      const [file, type] = FILES[what];
      return reply(200, await readFile(path.join(here, file)), type);
    }
    if (route === "GET state") return reply(200, await state());
    if (route === "GET progress") return reply(200, comparing ?? {});
    if (route === "POST compare") {
      if (comparing && !comparing.error) return reply(409, { error: "Already comparing" });
      comparing = { done: 0, total: 1 };
      compareAll((p) => (comparing = p)).then(
        () => (comparing = null),
        (e) => (comparing = { error: e.message }),
      );
      return reply(200, {});
    }
    if (route === "DELETE recordings") {
      const ours = [...clips.map((c) => `${c.id}.wav`), "said.json", "results.json"];
      for (const file of ours) await rm(path.join(folder, file), { force: true });
      return reply(200, {});
    }
    // From here on, only for a sentence on the list.
    if (!known(id)) return reply(404, { error: "Not found" });
    if (route === "GET clip") return reply(200, await readFile(wav(id)), "audio/wav");
    if (route === "PUT clip") {
      const sound = await body(request, 8_000_000);
      if (sound.toString("latin1", 0, 4) !== "RIFF") return reply(400, { error: "Not a WAV file" });
      await writeFile(wav(id), sound);
      return reply(200, {});
    }
    if (route === "PUT said") {
      const said = await readJson("said.json", {});
      const text = (await body(request, 4000)).toString("utf8").trim();
      if (text) said[id] = text;
      else delete said[id];
      await writeFile(path.join(folder, "said.json"), JSON.stringify(said, null, 1));
      return reply(200, {});
    }
    reply(404, { error: "Not found" });
  } catch (e) {
    reply(500, { error: e.message });
  }
});

server.listen(0, "127.0.0.1", () => {
  const address = `http://127.0.0.1:${server.address().port}/${secret}/`;
  console.log(`\nThe voice test is open in your browser:\n  ${address}\n\nRecordings are kept in:\n  ${folder}\n\nClose this window when you are done.`);
  if (!args.includes("--no-open")) spawn("explorer.exe", [address], { stdio: "ignore" });
});
