/**
 * Only the newest of several questions counts: an answer that comes after another profile was picked, or after the
 * same was asked again, is dropped.
 *
 *     const asked = latest();
 *     const mine = asked.next();
 *     const v = await …;
 *     if (!mine()) return;
 */
export function latest() {
  let now = 0;
  return {
    /** A new question; the returned function tells whether it still is the newest. */
    next(): () => boolean {
      const id = ++now;
      return () => id === now;
    },
    /** None of the answers on their way counts any more. */
    drop() {
      now++;
    },
  };
}
