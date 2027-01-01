import { ApiError, api } from "./api";

/** Large enough for speed, small enough to lose little when Wi-Fi drops. */
const CHUNK = 16 * 1024 * 1024;
/** After a failure: a refusal is then always readable, and little is lost. */
const PROBE = 64 * 1024;
const FILES_PER_REQUEST = 500;
const RETRY_DELAYS = [500, 1000, 2000, 4000, 8000, 10_000, 10_000];

interface Job {
  id: string;
  file: File;
  offset: number;
  abort: AbortController;
  hash?: Promise<string | null>;
}

export interface UploaderEvents {
  /** The browser lost access to a file, which only this page can know. */
  onUnreadable(id: string): void;
  onError(code: string): void;
  onSessionEnded(): void;
}

/** Keeps the selected files and sends them a few at a time. */
export class Uploader {
  private readonly jobs = new Map<string, Job>();
  private readonly queue: string[] = [];
  private readonly running = new Set<string>();
  maxConcurrent = 3;

  constructor(private readonly events: UploaderEvents) {}

  /** False after a page refresh: the user must then choose the file again. */
  has(id: string): boolean {
    return this.jobs.has(id);
  }

  get active(): boolean {
    return this.running.size > 0 || this.queue.length > 0;
  }

  async add(files: File[]): Promise<void> {
    for (let start = 0; start < files.length; start += FILES_PER_REQUEST) {
      const part = files.slice(start, start + FILES_PER_REQUEST);
      try {
        const accepted = await api.createUploads(
          part.map((file) => ({
            path: file.webkitRelativePath || file.name,
            size: file.size,
            modified: file.lastModified,
          })),
        );
        accepted.forEach(({ id, received, state }, index) => {
          const file = part[index];
          if (!file || state === "skipped") return;
          this.jobs.set(id, { id, file, offset: received, abort: new AbortController() });
          if (state === "queued") this.enqueue(id);
        });
      } catch (error) {
        this.events.onError(error instanceof ApiError ? error.code : "interrupted");
        return;
      }
    }
  }

  /** Starts or continues. Does nothing when the file is already being sent. */
  enqueue(id: string): void {
    if (!this.jobs.has(id) || this.running.has(id) || this.queue.includes(id)) return;
    this.queue.push(id);
    this.next();
  }

  /** Stops sending but keeps the file, so that it can continue. */
  pause(id: string): void {
    this.dequeue(id);
    this.jobs.get(id)?.abort.abort();
  }

  forget(id: string): void {
    this.pause(id);
    this.jobs.delete(id);
  }

  private dequeue(id: string): void {
    const index = this.queue.indexOf(id);
    if (index >= 0) this.queue.splice(index, 1);
  }

  private next(): void {
    while (this.running.size < this.maxConcurrent) {
      const id = this.queue.shift();
      const job = id && this.jobs.get(id);
      if (!job) return;
      this.running.add(job.id);
      job.abort = new AbortController();
      void this.send(job).finally(() => {
        this.running.delete(job.id);
        this.next();
      });
    }
  }

  private async send(job: Job): Promise<void> {
    job.hash ??= hashFile(job.file);
    let failures = 0;
    while (!job.abort.signal.aborted) {
      try {
        if (job.offset < job.file.size) {
          const chunk = job.file.slice(job.offset, job.offset + (failures > 0 ? PROBE : CHUNK));
          job.offset = await api.chunk(job.id, job.offset, chunk, job.abort.signal);
          failures = 0;
          continue;
        }
        await api.complete(job.id, await job.hash);
        this.jobs.delete(job.id);
        return;
      } catch (error) {
        if (job.abort.signal.aborted) return;
        if (error instanceof ApiError) {
          if (error.code === "offset" && error.received !== undefined) {
            // The computer knows best how much it has stored.
            job.offset = error.received;
            failures += 1;
          } else if (error.status === 401) {
            this.events.onSessionEnded();
            return;
          } else if (error.status === 404 || error.status === 410) {
            this.jobs.delete(job.id);
            return;
          } else if (error.code === "interrupted") {
            failures += 1;
          } else {
            // Paused, or a failure that the computer already reported.
            if (error.code === "checksum") job.offset = 0;
            return;
          }
        } else {
          if (!(await readable(job.file, job.offset))) {
            this.events.onUnreadable(job.id);
            this.jobs.delete(job.id);
            return;
          }
          failures += 1;
        }
        const delay = RETRY_DELAYS[failures - 1];
        // Stays interrupted; continues when the connection returns.
        if (delay === undefined) return;
        await new Promise((resolve) => setTimeout(resolve, delay));
      }
    }
  }
}

async function readable(file: File, offset: number): Promise<boolean> {
  try {
    await file.slice(offset, offset + 1).arrayBuffer();
    return true;
  } catch {
    return false;
  }
}

function hashFile(file: File): Promise<string | null> {
  return new Promise((resolve) => {
    try {
      const worker = new Worker(new URL("./hash.worker.ts", import.meta.url), { type: "module" });
      const finish = (value: string | null) => {
        worker.terminate();
        resolve(value);
      };
      worker.onmessage = (event: MessageEvent<string | null>) => finish(event.data);
      worker.onerror = () => finish(null);
      worker.postMessage(file);
    } catch {
      resolve(null); // The transfer still works, but is not checked.
    }
  });
}
