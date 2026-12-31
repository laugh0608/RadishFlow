export function plainActivation(e: KeyboardEvent) {
  return !e.repeat && !e.isComposing && e.keyCode !== 229 &&
    !e.metaKey && !e.ctrlKey && !e.altKey && !e.shiftKey
}

// Keep the actual node, never an ID that a replacement view might reuse.
export function restorePanelFocus(root: HTMLElement | null, owner: EventTarget | null) {
  if (!root) return
  if ((owner instanceof HTMLElement || owner instanceof SVGElement) && root.contains(owner)) {
    owner.focus({ preventScroll: true })
    if (document.activeElement === owner) return
  }
  // The opener may have disappeared while the command box was active.
  for (const selector of [
    '#finder', '#tray .dismiss', '.stream-table [data-column][tabindex="0"]', '.sheet-body > .grid-scroll',
    '.process-diagram [aria-pressed=true]', '.process-diagram', '#project',
  ]) {
    const target = root.querySelector<HTMLElement | SVGElement>(selector)
    if (!target) continue
    target.focus({ preventScroll: true })
    if (document.activeElement === target) return
  }
}
