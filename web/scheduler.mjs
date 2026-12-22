// Priority scheduler for interactive editing vs background batch export.
// Coalesces rapid slider updates, discards stale photo/edit revisions and yields
// background work whenever interactive preview or navigation is pending.
export function createScheduler({
  scheduleFrame = (cb) => requestAnimationFrame(cb),
  cancelFrame = (id) => cancelAnimationFrame(id),
  yieldTick = () => new Promise((resolve) => setTimeout(resolve, 0)),
  now = () => performance.now(),
  sliceBudgetMs = 12,
} = {}) {
  let photoRevision = 0;
  let editRevision = 0;
  let interactiveCount = 0;
  let pendingFrameId = null;
  let pendingPreview = false;
  let lastInteractiveAt = -Infinity;
  const idleWaiters = [];

  function notifyIdle() {
    if (interactiveCount > 0 || pendingPreview) return;
    while (idleWaiters.length) idleWaiters.shift()();
  }

  return {
    nextPhotoRevision() {
      photoRevision += 1;
      editRevision += 1;
      lastInteractiveAt = now();
      return { photoRevision, editRevision };
    },
    nextEditRevision() {
      editRevision += 1;
      lastInteractiveAt = now();
      return editRevision;
    },
    isCurrentPhoto(rev) {
      return rev === photoRevision;
    },
    isCurrentEdit(rev) {
      return rev === editRevision;
    },
    beginInteractive() {
      interactiveCount += 1;
      lastInteractiveAt = now();
      let released = false;
      return () => {
        if (released) return;
        released = true;
        interactiveCount = Math.max(0, interactiveCount - 1);
        notifyIdle();
      };
    },
    schedulePreview(rev, renderFn) {
      if (pendingFrameId !== null) {
        cancelFrame(pendingFrameId);
        pendingFrameId = null;
      }
      pendingPreview = true;
      lastInteractiveAt = now();
      pendingFrameId = scheduleFrame(() => {
        pendingFrameId = null;
        try {
          if (rev === editRevision) renderFn(rev);
        } finally {
          pendingPreview = false;
          notifyIdle();
        }
      });
    },
    cancelPreview() {
      if (pendingFrameId !== null) {
        cancelFrame(pendingFrameId);
        pendingFrameId = null;
      }
      pendingPreview = false;
      notifyIdle();
    },
    shouldYield(sliceStartMs = null) {
      if (interactiveCount > 0 || pendingPreview) return true;
      if (now() - lastInteractiveAt < 32) return true;
      if (sliceStartMs !== null && now() - sliceStartMs >= sliceBudgetMs) {
        return true;
      }
      return false;
    },
    async yieldToInteractive() {
      if (interactiveCount > 0 || pendingPreview) {
        await new Promise((resolve) => idleWaiters.push(resolve));
      }
      await yieldTick();
    },
    snapshot() {
      return {
        photoRevision,
        editRevision,
        interactiveCount,
        pendingPreview,
      };
    },
  };
}
