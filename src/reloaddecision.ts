// What to do with an outside change to an open file, and with the buffer
// once the file has been read again. Pure decisions pulled out of main.ts,
// which isn't unit-testable (see backupflush.ts's header).

import { fingerprintsEqual } from "./savemutex";

/** Whether a watcher event can be ignored because the file on disk is still
 *  the version this tab is based on. The watcher also reports tags, extended
 *  attributes, and permissions.
 *
 *  A clean tab is always read again: a fingerprint is only size and
 *  modification time (plus the file's identity on Unix), so it misses a
 *  rewrite of the same size that keeps the time, and reading the same text
 *  again changes nothing on screen. With unsaved edits it would mean a
 *  question, and in a large-file window a jump to the top, so those rely on
 *  the fingerprint, exactly as saving does. */
export function isUnchangedOnDisk(opts: {
  dirty: boolean;
  truncated: boolean;
  /** Null when the file can't be read right now. */
  current: unknown;
  known: unknown;
}): boolean {
  if (!opts.dirty && !opts.truncated) return false;
  return opts.current !== null && fingerprintsEqual(opts.current, opts.known);
}

export type ReloadPlan =
  /** Same text: keep the buffer, with its undo history and scroll position. */
  | { keepBuffer: true }
  | { keepBuffer: false; cursor: number };

export function planReload(opts: {
  /** The old or the new content is one window of a large file. */
  windowed: boolean;
  oldText: string;
  newText: string;
  cursor: number;
}): ReloadPlan {
  // A large-file window starts over at the top of the file.
  if (opts.windowed) return { keepBuffer: false, cursor: 0 };
  if (opts.oldText === opts.newText) return { keepBuffer: true };
  let cursor = Math.min(opts.cursor, opts.newText.length);
  const before = opts.newText.charCodeAt(cursor - 1);
  const after = opts.newText.charCodeAt(cursor);
  // Never between the two halves of a surrogate pair.
  if (before >= 0xd800 && before < 0xdc00 && after >= 0xdc00 && after < 0xe000) {
    cursor -= 1;
  }
  return { keepBuffer: false, cursor };
}
