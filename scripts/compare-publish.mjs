// Compare the final publication step. Never execute an arbitrary Electron bundle.
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { execFileSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { createRequire } from "node:module";
const [archive, jpeg, bench] = process.argv.slice(2);
if (!bench)
  throw Error(
    "Expected LK ASAR archive, sample JPEG and compiled publish example",
  );
const bytes = readFileSync(archive);
const size = bytes.readUInt32LE(12);
const header = JSON.parse(bytes.subarray(16, 16 + size));
const entry = header.files.out.files.main.files["lk-export-subfolder-v1.cjs"];
const offset = 8 + bytes.readUInt32LE(4) + Number(entry.offset);
const script = bytes.subarray(offset, offset + entry.size);
assert.equal(
  createHash("sha256").update(script).digest("hex"),
  "8ac057fb9af5c18f5bae71e6cdca0a08c5e152d0610354a36219935f17dc51d0",
  "Expected the reviewed LK output manager",
);
const sample = readFileSync(jpeg);
const count = 24;
const rows = Array.from({ length: count }, (_, i) => ({
  name: "Ảnh " + i + ".jpg",
  fileid: String(i + 1),
}));
const base = mkdtempSync(join(tmpdir(), "pk-publish-"));
try {
  const file = join(base, "reference.cjs");
  writeFileSync(file, script);
  const { createOutputManager } = createRequire(import.meta.url)(file);
  async function original(root) {
    const m = createOutputManager({
      stateRoot: () => join(root, "state"),
      stageRoot: () => join(root, "stage"),
      findMetadata: () => null,
    });
    const job = await m.prepare(
      {
        exportList: { location: 0, lkMagicSourceSubfolder: true },
        exportFile: rows,
      },
      rows.map((row) => ({ ...row, path: join(root, row.name) })),
    );
    m.bind(job, 123);
    const records = rows.map((row) => ({
      file_path: join(job.stage, row.name),
      file_id: row.fileid,
    }));
    for (const r of records) writeFileSync(r.file_path, sample);
    const event = JSON.stringify({ id: 123, status: 2, success_count: count });
    const start = performance.now();
    await m.decorateEvent(event, async () => records);
    return performance.now() - start;
  }
  const results = [[], []];
  for (let i = 0; i < 10; i++) {
    for (const version of [i % 2, 1 - (i % 2)]) {
      const root = mkdtempSync(join(base, "run-"));
      const elapsed = version
        ? Number(
            execFileSync(resolve(bench), [resolve(jpeg), root], {
              encoding: "utf8",
            }),
          )
        : await original(root);
      for (const row of rows)
        assert.ok(
          sample.equals(
            readFileSync(join(root, version ? "PK-Foto" : "LKmagic", row.name)),
          ),
        );
      if (i >= 2) results[version].push(elapsed);
      rmSync(root, { recursive: true });
    }
  }
  console.log({
    sampleBytes: sample.length,
    count,
    iterations: results,
    medianMs: results.map((times) => {
      const sorted = times.toSorted((a, b) => a - b);
      return (sorted[3] + sorted[4]) / 2;
    }),
  });
} finally {
  rmSync(base, { recursive: true });
}
