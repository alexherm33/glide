/**
 * SHA-256 away from the page's own thread. The browser's built-in version is
 * not available on local HTTP pages, hence the library.
 */
import { sha256 } from "@noble/hashes/sha2.js";
import { bytesToHex } from "@noble/hashes/utils.js";

const BLOCK = 4 * 1024 * 1024;

self.onmessage = async (event: MessageEvent<File>) => {
  const file = event.data;
  try {
    const hash = sha256.create();
    for (let offset = 0; offset < file.size; offset += BLOCK) {
      const block = await file.slice(offset, offset + BLOCK).arrayBuffer();
      hash.update(new Uint8Array(block));
    }
    self.postMessage(bytesToHex(hash.digest()));
  } catch {
    self.postMessage(null);
  }
};
