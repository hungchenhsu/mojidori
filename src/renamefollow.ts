// Confirms that a file was renamed before its tab follows it (issue #280).
//
// Some programs save by renaming the old file and then writing a new one
// under the old name. In between, that looks like a rename.

const SETTLE_MS = 700;

type LookUp = (path: string) => Promise<string | null>;

/** One rename is reported several times, and each look-up reads the folder. */
const running = new Map<string, Promise<string | null>>();

/** The new path if `path` is gone and `lookUp` finds the same file twice,
 *  a moment apart; null otherwise. */
export function confirmRename(
  path: string,
  lookUp: LookUp,
  settleMs = SETTLE_MS,
): Promise<string | null> {
  let result = running.get(path);
  if (!result) {
    result = lookUpTwice(path, lookUp, settleMs).finally(() => running.delete(path));
    running.set(path, result);
  }
  return result;
}

async function lookUpTwice(path: string, lookUp: LookUp, settleMs: number) {
  const first = await lookUp(path).catch(() => null);
  if (first === null) return null;
  await new Promise((resolve) => setTimeout(resolve, settleMs));
  const second = await lookUp(path).catch(() => null);
  return second === first ? first : null;
}
