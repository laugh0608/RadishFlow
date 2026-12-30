import { test } from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { reviewComponents } from '../src/componentSelection.ts'

const load = name => JSON.parse(readFileSync(
  new URL('../../../examples/automation/pr76-v17-synthetic/' + name, import.meta.url), 'utf8'))
const pkg = load('full-manifest.json')
const { components, streams } = load('acyclic.rfproj.json').document.flowsheet
const graph = {
  components: Object.values(components),
  streams: [{ tag: 'S-01', feed: { overallMoleFractions: streams['s-feed'].overall_mole_fractions } }],
}
const all = Object.keys(components)

test('bundled components follow engineering IDs despite an out-of-order manifest', () => {
  assert.notDeepEqual(pkg.componentIds, all)
  const { rows, ids, matching, warning } = reviewComponents(graph, pkg, 'first')
  assert.equal(matching, true)
  assert.equal(warning, '')
  assert.deepEqual(ids, all)
  assert.deepEqual(rows.map(r => [r.name, r.fraction]), [
    ['Light', 0.22], ['Medium', 0.18], ['Heavy', 0.25], ['Heaviest', 0.35],
  ])
})

test('a partial selection keeps explicit zero references and expires with the candidate', () => {
  const other = structuredClone(graph)
  other.streams[0].feed.overallMoleFractions[all[0]] = 0
  const draft = { candidateId: 'first', ids: all.slice(1) }
  const edited = reviewComponents(other, pkg, 'first', draft)
  assert.equal(edited.rows[0].fraction, 0)
  assert.match(edited.warning, /S-01.*Light/)
  assert.deepEqual(edited.ids, all.slice(1))
  assert.deepEqual(reviewComponents(other, pkg, 'second', draft).ids, all)
  assert.deepEqual(reviewComponents(other, pkg, null, draft).ids, all)
})

test('missing, duplicated or extra component IDs cannot be confirmed', () => {
  for (const componentIds of [all.slice(1), [...all, 'extra'], [...all, all[0]], [...all.slice(1), 'extra']]) {
    const review = reviewComponents(graph, { ...pkg, componentIds }, 'first')
    assert.equal(review.matching, false)
    assert.match(review.warning, /不匹配/)
  }
  assert.equal(reviewComponents(graph, null, null).matching, false)
})
