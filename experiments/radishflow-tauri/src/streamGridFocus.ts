import type { Cell } from './streamGrid'
import type { Position } from './streamNavigation'

export function gridCell(target: EventTarget | null): Cell | undefined {
  if (!(target instanceof Element)) return
  const row = target.closest<HTMLTableRowElement>('tr[data-row]')
  const id = row?.dataset.row
  const owner = target.closest<HTMLElement>('[data-column],button')
  if (!id || !owner || !row.querySelector('button:enabled')) return
  return { id, column: owner.dataset.column ?? 'tag' }
}

export function findCell(grid: HTMLElement, { id, column }: Cell) {
  return grid.querySelector<HTMLElement>(
    'tr[data-row="' + CSS.escape(id) + '"] [data-column="' + CSS.escape(column) + '"]')
}

// scrollIntoView alone can hide a cell behind either sticky header. Measure
// the actual row and tag widths, including when the window has been resized.
export function revealCell(grid: HTMLElement, cell: HTMLElement, preserveVisible = false) {
  const row = cell.closest('tr')
  const header = grid.querySelector('thead')
  if (!row || !header || !row.cells.length) return
  const box = grid.getBoundingClientRect()
  const rect = row.getBoundingClientRect()
  const top = box.top + header.getBoundingClientRect().height
  const bottom = box.top + grid.clientHeight
  const target = cell.getBoundingClientRect()
  if (!preserveVisible || target.bottom <= top || target.top >= bottom) {
    if (rect.top < top) grid.scrollTop += rect.top - top
    else if (rect.bottom > bottom) grid.scrollTop += rect.bottom - bottom
  }
  if (cell.dataset.column === 'tag') return
  const left = box.left + row.cells[0].getBoundingClientRect().width
  const right = box.left + grid.clientWidth
  if (preserveVisible && target.right > left && target.left < right) return
  if (target.left < left || target.width > right - left) grid.scrollLeft += target.left - left
  else if (target.right > right) grid.scrollLeft += target.right - right
}

// Only follow keyboard focus on a window resize. Observing every grid layout
// would also undo a user's scroll or the saved position of a partly visible tag.
export function followGridResize(grid: HTMLElement) {
  const resize = () => {
    const cell = document.activeElement
    if (cell instanceof HTMLElement && cell.hasAttribute('data-column') && grid.contains(cell)) {
      revealCell(grid, cell)
    }
  }
  window.addEventListener('resize', resize)
  return () => window.removeEventListener('resize', resize)
}

export function restoreTable(page: HTMLElement, grid: HTMLElement, cell: HTMLElement, position: Position) {
  const restore = () => {
    page.scrollTop = position.pageTop
    grid.scrollTop = position.top
    grid.scrollLeft = position.left
    // Keep partial rows and columns at their saved offsets. Only recover a
    // hidden target, e.g. after the streams or components have moved.
    revealCell(grid, cell, true)
  }
  restore()
  cell.focus({ preventScroll: true })
  // WebKit may scroll again after AXPress. A new user gesture always wins.
  const input = new AbortController()
  const frame = requestAnimationFrame(() => {
    input.abort()
    if (document.activeElement === cell) restore()
  })
  const cancel = () => {
    input.abort()
    cancelAnimationFrame(frame)
  }
  for (const event of ['wheel', 'pointerdown', 'keydown', 'focusout']) {
    page.addEventListener(event, cancel, { capture: true, passive: true, signal: input.signal })
  }
  return cancel
}
