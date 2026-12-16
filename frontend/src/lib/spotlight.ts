/**
 * Smoothly scrolls to a `[data-ai-target="..."]` element (waiting briefly for async data loads)
 * and applies a transient spotlight ring animation so the user sees what the AI navigated to.
 */
export function triggerAiSpotlight(targets: (string | undefined | null)[]): () => void {
  const cleanTargets = targets.filter((t): t is string => !!t && t.trim().length > 0);
  if (cleanTargets.length === 0) return () => {};

  let cancelled = false;
  let attempts = 0;
  let timerId: number | null = null;
  let cleanupTimerId: number | null = null;
  let activeEl: HTMLElement | null = null;

  const tryLocate = () => {
    if (cancelled) return;
    for (const target of cleanTargets) {
      const escaped = typeof CSS !== 'undefined' && CSS.escape ? CSS.escape(target) : target;
      const el = document.querySelector<HTMLElement>(`[data-ai-target="${escaped}"]`);
      if (el) {
        activeEl = el;
        el.scrollIntoView({ behavior: 'smooth', block: 'center' });
        el.classList.remove('ai-spotlight-pulse');
        // Force reflow so repeated spotlights on the same target re-trigger animation
        void el.offsetWidth;
        el.classList.add('ai-spotlight-pulse');
        cleanupTimerId = window.setTimeout(() => {
          el.classList.remove('ai-spotlight-pulse');
        }, 2800);
        return;
      }
    }
    attempts += 1;
    if (attempts < 25) {
      timerId = window.setTimeout(tryLocate, 100);
    }
  };

  timerId = window.setTimeout(tryLocate, 80);

  return () => {
    cancelled = true;
    if (timerId !== null) window.clearTimeout(timerId);
    if (cleanupTimerId !== null) window.clearTimeout(cleanupTimerId);
    if (activeEl) activeEl.classList.remove('ai-spotlight-pulse');
  };
}
