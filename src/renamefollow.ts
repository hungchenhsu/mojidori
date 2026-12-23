// Confirms that a file was renamed before its tab follows it (issue #280).
//
// Some programs save by renaming the old file and then writing a new one
// under the old name. In between, that looks like a rename.

const SETTLE_MS = 700;

/** The new path if `path` is gone and `lookUp` finds the same file twice,
 *  a moment apart; null otherwise. */
export async function confirmRename(
  path: string,
  lookUp: (path: string) => Promise<string | null>,
  settleMs = SETTLE_MS,
): Promise<string | null> {
  const first = await lookUp(path).catch(() => null);
  if (first === null) return null;
  await new Promise((resolve) => setTimeout(resolve, settleMs));
  const second = await lookUp(path).catch(() => null);
  return second === first ? first : null;
}
