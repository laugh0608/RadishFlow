import assert from 'node:assert/strict'
import test from 'node:test'
import { isTablePaste, pasteTooLarge, validPaste } from '../src/feedPaste.ts'

test('spreadsheet scalars stay native but empty columns and extra rows must reach the host', () => {
  for (const text of ['0', '0.23 mol/mol', '5\n', '15\r\n']) assert.equal(isTablePaste(text), false)
  for (const text of ['5\t', '5\n\n', '5\r6', '5\n6\n', '\t0\r\n']) assert.equal(isTablePaste(text), true)
})

test('paste size limit is measured in UTF-8 bytes', () => {
  assert.equal(pasteTooLarge('x'.repeat(256 * 1024)), false)
  assert.equal(pasteTooLarge('x'.repeat(256 * 1024) + '0'), true)
  assert.equal(pasteTooLarge('数'.repeat(100000)), true)
})

function table() {
  const fractions = ['B', 'A', 'C'].map(componentId => ({ componentId, units: ['mol%', 'mol/mol'] }))
  const rows = Array.from({ length: 64 }, (_, r) => ({
    total: 1, normalized: true,
    cells: fractions.map(({ componentId }, c) => ({
      componentId, text: ['20', '30', '50'][c], sourceRow: r + 1, sourceColumn: c + 1, error: null,
    })),
  }))
  return { fractions, paste: { previewId: 'recipe', valid: true, sourceUnit: 'mol%', rows } }
}

test('preview frames must preserve component order, host verdicts and the source rectangle', () => {
  assert.equal(validPaste(table()), true)
  for (const change of [
    p => { p.rows[0].cells.reverse() },
    p => { p.previewId = '' },
    p => { p.sourceUnit = 'Pa' },
    p => { p.rows[63].cells[2].error = 'invalid' },
    p => { p.rows[63].cells[2].sourceColumn = 1 },
    p => { p.rows[63].cells[2].sourceRow = 0 },
    p => { p.rows[63].total = null },
    p => { p.rows[0].normalized = false },
    p => { p.rows[0].cells.pop() },
    p => { p.rows.length = 0 },
  ]) {
    const feed = table()
    change(feed.paste)
    assert.equal(validPaste(feed), false)
  }
  const feed = table()
  feed.paste.rows[63].cells[2].error = '格式错误'
  Object.assign(feed.paste.rows[63], { total: null, normalized: false })
  feed.paste.valid = false
  assert.equal(validPaste(feed), true)
})

test('a partial vertical preview carries no invented coordinates for unchanged drafts', () => {
  const feed = table()
  feed.paste.rows.length = 1
  const cells = feed.paste.rows[0].cells
  Object.assign(cells[0], { sourceRow: null, sourceColumn: null })
  Object.assign(cells[1], { sourceRow: 1, sourceColumn: 1 })
  Object.assign(cells[2], { sourceRow: 2, sourceColumn: 1 })
  assert.equal(validPaste(feed), true)
  cells[0].sourceRow = 1
  assert.equal(validPaste(feed), false)
})
