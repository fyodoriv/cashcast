// Reads a ZIP file in memory (stored and deflated entries), for brokers that
// send statements as one ZIP (E*TRADE ClientStatements_*.zip).

import { inflateRawSync } from "node:zlib";

export interface Entry {
  name: string;
  data: Buffer;
}

export function unzip(zip: Buffer): Entry[] {
  // The end-of-central-directory record is in the last 64 KiB + 22 bytes.
  let eocd = -1;
  for (let i = zip.length - 22; i >= Math.max(0, zip.length - 65_557); i--) {
    if (zip.readUInt32LE(i) === 0x06054b50) {
      eocd = i;
      break;
    }
  }
  if (eocd < 0) throw new Error("not a zip");
  const count = zip.readUInt16LE(eocd + 10);
  let at = zip.readUInt32LE(eocd + 16);
  const out: Entry[] = [];
  for (let n = 0; n < count; n++) {
    if (zip.readUInt32LE(at) !== 0x02014b50) throw new Error("bad zip directory");
    const method = zip.readUInt16LE(at + 10);
    const size = zip.readUInt32LE(at + 20);
    const nameLen = zip.readUInt16LE(at + 28);
    const extraLen = zip.readUInt16LE(at + 30);
    const commentLen = zip.readUInt16LE(at + 32);
    const local = zip.readUInt32LE(at + 42);
    const name = zip.subarray(at + 46, at + 46 + nameLen).toString("utf8");
    at += 46 + nameLen + extraLen + commentLen;
    if (name.endsWith("/")) continue;
    const base = name.split("/").pop() ?? name;
    if (base.startsWith(".") || name.includes("__MACOSX")) continue;
    const lNameLen = zip.readUInt16LE(local + 26);
    const lExtraLen = zip.readUInt16LE(local + 28);
    const start = local + 30 + lNameLen + lExtraLen;
    const raw = zip.subarray(start, start + size);
    if (method === 0) out.push({ name: base, data: Buffer.from(raw) });
    else if (method === 8) out.push({ name: base, data: inflateRawSync(raw) });
    else throw new Error("unsupported zip method");
  }
  return out;
}
