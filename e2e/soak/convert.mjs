// Batch bridge to the canonical converter (taigi-converter/) for the soak
// planner and checks: reads a JSON array of {text, from} on stdin
// (from = "tl" | "poj"), writes a JSON array of
// {tl_num, poj_num, tps} on stdout — TL and POJ with digit tones (POJ in its
// ASCII spelling, oo / nn, the way a POJ typist enters o͘ / ⁿ), TPS glyphs.
import { convert, toToneNumber, toToneNumberAscii } from "../../taigi-converter/src/converter.js";

let raw = "";
for await (const chunk of process.stdin) raw += chunk;
const input = JSON.parse(raw);
const output = input.map(({ text, from }) => {
  const tl = from === "tl" ? text : convert(text, from, "tl");
  return {
    tl_num: toToneNumber(tl),
    poj_num: toToneNumberAscii(convert(tl, "tl", "poj")),
    tps: convert(tl, "tl", "zhuyin"),
  };
});
process.stdout.write(JSON.stringify(output));
