// What a hot-exit backup must remember about the file it was based on, and
// when saving over that file needs a question first. Pure decisions pulled
// out of main.ts, which isn't unit-testable (see backupflush.ts's header).

export interface FileBaseline {
  /** The file had bytes that didn't decode; the buffer shows U+FFFD. */
  malformed: boolean;
  /** Opaque fingerprint of the file version the edits are based on. */
  fingerprint: unknown;
}

/** The part of a tab to store in session.json. Only unsaved text needs it:
 *  any other tab is read from disk again. */
export function baselineToStore(
  doc: FileBaseline & { dirty: boolean },
): FileBaseline {
  return doc.dirty
    ? { malformed: doc.malformed, fingerprint: doc.fingerprint }
    : { malformed: false, fingerprint: null };
}

/** The baseline of a restored tab. Both fields are absent in a session
 *  written by an older version, and an untitled document has no file. */
export function storedBaseline(
  file: Partial<FileBaseline> & { path: string | null },
): FileBaseline {
  return {
    malformed: file.malformed ?? false,
    fingerprint: file.path === null ? null : (file.fingerprint ?? null),
  };
}

/** Saving over the same file would destroy the bytes that didn't decode,
 *  and that file is the only place they exist. Save As leaves it alone. */
export function losesUndecodedBytes(opts: {
  malformed: boolean;
  oldPath: string | null;
  path: string;
}): boolean {
  return opts.malformed && opts.path === opts.oldPath;
}
