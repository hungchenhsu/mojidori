// Holds back everything that needs the tab list until the previous session
// has been restored.
//
// Restoring awaits IPC once per file, so other events can land in between:
// a menu command, a dropped file, an OS "Open With" request, or the window
// closing. Acting on a half-restored tab list is how user text gets lost —
// the close handler would replace session.json with a partial list, and
// switching tabs would stash the still-empty editor into a restored
// document. main.ts isn't unit-testable (see backupflush.ts's header), so
// the ordering lives here.

export interface StartupGate {
  /** True once the restored tabs are in place. */
  readonly isOpen: boolean;
  /** Resolves when the gate opens; already resolved afterwards. */
  readonly opened: Promise<void>;
  open(): void;
}

export function createStartupGate(): StartupGate {
  let isOpen = false;
  let resolveOpened!: () => void;
  const opened = new Promise<void>((resolve) => {
    resolveOpened = resolve;
  });
  return {
    get isOpen() {
      return isOpen;
    },
    opened,
    open(): void {
      isOpen = true;
      resolveOpened();
    },
  };
}

export interface LoadedSession<D> {
  docs: D[];
  /** The document that was active last time, or null when it could not be
   *  restored. Tracked per entry rather than by position, because entries
   *  that fail to load shift every later index. */
  active: D | null;
}

/** Load every session entry, in order, without touching the tab list.
 *  `load` resolves to null for an entry that can't be restored; a rejection
 *  is treated the same (the file may have been moved or deleted). */
export async function loadSessionDocs<F, D>(
  files: readonly F[],
  activeIndex: number,
  load: (file: F) => Promise<D | null>,
): Promise<LoadedSession<D>> {
  const docs: D[] = [];
  let active: D | null = null;
  for (const [index, file] of files.entries()) {
    const doc = await load(file).catch(() => null);
    if (doc === null) continue;
    docs.push(doc);
    if (index === activeIndex) active = doc;
  }
  return { docs, active };
}
