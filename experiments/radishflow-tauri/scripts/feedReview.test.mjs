import assert from 'node:assert/strict'
import test from 'node:test'
import { feedFields, feedTotal } from '../src/feedReview.ts'

const fractions = [
  { componentId: 'comp-b', unit: 'mol%', text: '29.999999999999996', applied: '30', dirty: true },
  { componentId: 'comp-a', unit: 'mol%', text: '1e-', applied: '70', dirty: true },
]

test('feed controls follow component IDs and retain exact text and applied values', () => {
  const feed = { temperature: {}, pressure: { dirty: true }, flow: {}, fractions }
  const fields = feedFields(feed, [{ id: 'comp-a', name: 'A' }, { id: 'comp-b', name: 'B' }])
  assert.deepEqual(fields.states.map(f => f.target.kind), ['temperature', 'pressure', 'flow'])
  assert.equal(fields.states[0].id, 'spec-value')
  assert.deepEqual(fields.fractions.map(f => f.label), ['B', 'A'])
  assert.deepEqual(fields.fractions[1].target, { kind: 'fraction', componentId: 'comp-a' })
  assert.deepEqual(fields.fractions.map(f => f.cell), fractions)
  assert.equal(fields.changed, 3)
  const reordered = feedFields({ ...feed, fractions: [...fractions].reverse() }, [])
  assert.equal(reordered.fractions[0].id, fields.fractions[1].id)
  assert.equal(reordered.fractions[0].label, 'comp-a')
})

test('a column unit switch changes the sum and deficit labels, never the canonical sum', () => {
  const under = { fractions, total: 0.98, normalized: false }
  assert.equal(feedTotal(under), '合计 98 mol% · 还差 2 mol%')
  const ratios = fractions.map(cell => ({ ...cell, unit: 'mol/mol' }))
  assert.equal(feedTotal({ ...under, fractions: ratios }), '合计 0.98 mol/mol · 还差 0.02 mol/mol')
  assert.equal(feedTotal({ ...under, total: 1.01 }), '合计 101 mol% · 超出 1 mol%')
  assert.equal(feedTotal({ ...under, total: null }), '合计待核对')
})

test('only host normalization permits a near-complete composition to appear complete', () => {
  const near = { fractions, total: 0.9999999999999999 }
  assert.equal(feedTotal({ ...near, normalized: true }), '合计 100 mol%')
  assert.match(feedTotal({ ...near, normalized: false }), /^合计 99\.9+.* · 还差 /)
})
