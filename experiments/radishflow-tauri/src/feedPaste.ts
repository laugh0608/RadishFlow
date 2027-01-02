import type { FeedDraftView } from './protocol.ts'

export type PasteEdit =
  | { kind: 'preview', anchor: string, componentIds: string[], sourceUnit: string, text: string }
  | { kind: 'accept', previewId: string, index: number }
  | { kind: 'cancel', previewId: string }
  | { kind: 'revert' }

type PasteCell = {
  componentId: string
  text: string
  error: string | null
  sourceRow: number | null
  sourceColumn: number | null
}

export type PastePreview = {
  previewId: string
  sourceUnit: string
  valid: boolean
  rows: { cells: PasteCell[], total: number | null, normalized: boolean }[]
}

export function pasteTooLarge(text: string) {
  const limit = 256 * 1024
  return text.length > limit || new TextEncoder().encode(text).length > limit
}

// A single spreadsheet cell often arrives with a final record terminator.
// Block multi-cell data before WebKit strips newlines from a text input.
export function isTablePaste(text: string) {
  return /[\t\r\n]/.test(text.replace(/\r?\n$/, ''))
}

function coordinate(n: number | null) {
  return n !== null && Number.isSafeInteger(n) && n > 0
}

// Validate transport shape and ordering only. Rust owns all numeric decisions.
export function validPaste(feed: FeedDraftView) {
  const p = feed.paste
  if (p === undefined) return true
  if (!p || typeof p.previewId !== 'string' || !p.previewId ||
      !feed.fractions[0].units.includes(p.sourceUnit) || !Array.isArray(p.rows) ||
      !p.rows.length || p.rows.length * feed.fractions.length > 4096) return false
  return p.rows.every((row, r) =>
    Array.isArray(row?.cells) && row.cells.length === feed.fractions.length &&
    typeof row.normalized === 'boolean' && (Number.isFinite(row.total) || (row.total === null && !row.normalized)) &&
    row.cells.every((cell, c) => {
      if (!cell || cell.componentId !== feed.fractions[c].componentId || typeof cell.text !== 'string' ||
          !(cell.error === null || (!row.normalized && typeof cell.error === 'string' && !!cell.error))) return false
      if (p.rows.length > 1) return cell.sourceRow === r + 1 && cell.sourceColumn === c + 1
      return (cell.sourceRow === null && cell.sourceColumn === null) ||
        (coordinate(cell.sourceRow) && coordinate(cell.sourceColumn))
    })) && p.valid === p.rows.every(row => row.normalized)
}
