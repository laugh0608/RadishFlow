import { test } from 'node:test'
import assert from 'node:assert/strict'
import { comparisonOptions, comparisonRows } from '../src/streamComparison.ts'
import { navigate, reconcile } from '../src/streamNavigation.ts'
import { valueText } from '../src/streamValues.ts'

const outlet = (streamId, name = 'outlet') => ({ streamId, name, kind: 'material', direction: 'outlet' })
function frame() {
  const streams = ['middle', 'aa', 'zz'].map(id => ({ id, tag: 'same', name: 'same' }))
  const graph = {
    documentId: 'doc', revision: 5, propertyPackageId: 'pkg',
    streams, components: [{ id: 'b' }, { id: 'a' }],
    units: [
      { id: 'feed', tag: 'F', kind: 'feed', ports: [outlet('middle')] },
      { id: 'd', tag: 'D', kind: 'flash_drum', ports: [
        outlet('aa', 'liquid'), { ...outlet('middle', 'inlet'), direction: 'inlet' }, outlet('zz', 'vapor'),
      ] },
    ],
  }
  const readings = { streams: [...streams].reverse().map(({ id }) => ({
    id, temperatureK: 300, pressurePa: 1e5, totalMolarFlowMolS: 2, overallMolarEnthalpyJPerMol: null,
    overallMoleFractions: { a: 0.1, b: 0.9 }, phases: [],
  })) }
  return { sessionId: 's', viewId: 'v', snapshot: { graph, result: { resultId: 'run1', readings } } }
}

function open(f) {
  const nav = navigate(reconcile(undefined, f), f, { type: 'table', mode: 'bottom' })
  return navigate(nav, f, { type: 'compare', pair: comparisonOptions(f.snapshot, nav.scope).initial })
}

test('prefer physical vapor and liquid from one drum regardless of order, tags or reading order', () => {
  const s = frame().snapshot
  const { initial, choices, pair } = comparisonOptions(s, 'scope', 'middle')
  assert.deepEqual(initial, pair('zz', 'aa'))
  assert.equal(choices.get('zz').result.id, 'zz')
  assert.equal(choices.get('middle').route, 'F / outlet → D / inlet')
  assert.equal(choices.get('aa').route, 'D / liquid → 流程外')
  assert.notEqual(choices.get('zz').label, choices.get('aa').label)
  assert.equal(pair('zz', 'zz'), undefined)
  assert.equal(pair('zz', 'unknown'), undefined)
  s.graph.units[1].kind = 'splitter'
  const options = comparisonOptions(s, 'scope', 'middle')
  assert.deepEqual(options.initial, options.pair('middle', 'aa'))
})

test('prefer the selected drum, never combine products of separate drums by default', () => {
  const s = frame().snapshot
  const drum = structuredClone(s.graph.units[1])
  drum.id = 'second'
  drum.ports = [outlet('v', 'vapor'), outlet('l', 'liquid')]
  s.graph.units.push(drum)
  for (const id of ['v', 'l']) {
    s.graph.streams.push({ id })
    s.result.readings.streams.push({ id })
  }
  const options = () => comparisonOptions(s, 'scope', 'l')
  assert.deepEqual(options().initial, options().pair('v', 'l'))
  drum.ports.shift()
  assert.deepEqual(options().initial, options().pair('zz', 'aa'))
})

test('no stale, unconnected, duplicate or second missing candidate', () => {
  const s = frame().snapshot
  const options = () => comparisonOptions(s, 'scope')
  s.graph.units[1].ports[0].kind = 'energy'
  s.graph.units[0].ports[0].streamId = null
  assert.equal(options().choices.size, 1)
  assert.equal(options().initial, undefined)
  assert.match(options().reason, /两股/)
  s.result.readings.streams.push({ id: 'zz' })
  assert.match(options().reason, /重复/)
  s.result.readings.streams = [{ id: 'ghost' }]
  assert.equal(options().choices.size, 0)
  s.result = null
  assert.match(options().reason, /当前结果/)
})

test('row deltas use unrounded operands and component IDs, keeping real zero and blank enthalpy', () => {
  const s = frame().snapshot
  const [a, b] = s.result.readings.streams
  b.temperatureK += 1e-9
  b.overallMoleFractions = { b: 1, a: 0 }
  b.phases.push({ label: 'vapor', phaseFraction: 1, moleFractions: b.overallMoleFractions })
  a.phases.push({ label: 'liquid', phaseFraction: 1, moleFractions: a.overallMoleFractions })
  const rows = comparisonRows(s.graph.components, a, b)
  const read = key => rows.find(row => row.key === key).values
  assert.equal(valueText(a.temperatureK), valueText(b.temperatureK))
  assert.equal(read('temperatureK')[2], b.temperatureK - a.temperatureK)
  assert.match(valueText(read('temperatureK')[2]), /e-10|e-9/)
  assert.deepEqual(read('pressurePa'), [1e5, 1e5, 0])
  assert.deepEqual(read('component:a'), [10, 0, -10])
  assert.deepEqual(read('component:b'), [90, 100, (1 - 0.9) * 100])
  assert.deepEqual(read('overallMolarEnthalpyJPerMol'), [undefined, undefined, undefined])
  assert.deepEqual(read('liquid:flow'), [2, undefined, undefined])
  assert.deepEqual(read('vapor:b:composition'), [undefined, 100, undefined])
})

test('an empty outlet contributes zero total flow but no fallback fractions, phases or deltas for absent data', () => {
  const s = frame().snapshot
  const [a, b] = s.result.readings.streams
  a.overallMolarEnthalpyJPerMol = 0
  b.totalMolarFlowMolS = 0
  const rows = comparisonRows(s.graph.components, a, b)
  const read = key => rows.find(row => row.key === key).values
  assert.deepEqual(read('totalMolarFlowMolS'), [2, 0, -2])
  assert.deepEqual(read('component:a'), [10, undefined, undefined])
  assert.deepEqual(read('overallMolarEnthalpyJPerMol'), [0, undefined, undefined])
  assert.deepEqual(read('liquid:fraction'), [undefined, undefined, undefined])
})

const position = { left: 50, top: 132, pageTop: 0 }
function locate(f, nav, id) {
  return navigate(nav, f, { type: 'locate', pair: nav.pair, id, position })
}

test('swap and reselect are local, refuse stale actions, and return to the right side and scroll position', () => {
  const f = frame()
  const copy = structuredClone(f)
  const nav = open(f)
  const { pair } = comparisonOptions(f.snapshot, nav.scope)
  assert.equal(nav.mode, 'expanded')
  assert.equal(locate(f, nav, 'middle'), nav)
  assert.equal(navigate(nav, f, { type: 'compare', previous: nav.pair,
    pair: { ...nav.pair, other: 'zz' } }), nav)
  const swap = { type: 'compare', pair: pair('aa', 'zz'), previous: nav.pair }
  const swapped = navigate(nav, f, swap)
  assert.equal(swapped.pair.reference, 'aa')
  const chosen = navigate(swapped, f, { type: 'compare', pair: pair('middle', 'zz'), previous: swapped.pair })
  assert.equal(chosen.pair.reference, 'middle')
  assert.equal(navigate(chosen, f, swap), chosen)
  assert.equal(navigate(chosen, f, { type: 'tab', tab: 'values' }).pair, undefined)
  for (const mode of ['bottom', 'expanded']) {
    const resized = navigate(chosen, f, { type: 'table', mode })
    for (const id of ['middle', 'zz']) {
      const diagram = locate(f, resized, id)
      assert.equal(diagram.focus.at, 'diagram')
      const details = navigate(diagram, f, { type: 'details', id })
      const back = navigate(details, f, { type: 'return' })
      assert.equal(back.mode, mode)
      assert.deepEqual(back.pair, chosen.pair)
      assert.equal(back.focus.id, id)
      assert.equal(back.focus.restore.top, 132)
    }
  }
  assert.deepEqual(f, copy)
})

test('pending drafts, sorting and renaming retain the same accepted pair', () => {
  const f = frame()
  const nav = open(f)
  f.snapshot.controls = { pendingDrafts: 1 }
  f.snapshot.graph.components.reverse()
  f.snapshot.graph.units[1].ports.reverse()
  f.snapshot.graph.streams[1].tag = 'new'
  assert.equal(reconcile(nav, f), nav)
})

test('withdrawal, rerun, scope, package, stream and port changes invalidate comparison, return and old clicks', () => {
  for (const change of [
    f => { f.snapshot.result = null },
    f => { f.snapshot.result.resultId = 'run2' },
    f => { f.viewId = 'v2' },
    f => { f.sessionId = 's2' },
    f => { f.snapshot.graph.documentId = 'doc2' },
    f => { f.snapshot.graph.revision++ },
    f => { f.snapshot.graph.propertyPackageId = 'next' },
    f => { f.snapshot.result.readings.streams.shift() },
    f => { f.snapshot.graph.units[1].ports[0].streamId = null },
    f => { f.snapshot.graph.units[1].ports[0].name = 'product' },
    f => { f.snapshot.graph.units[1].ports.push({ ...outlet('zz'), direction: 'inlet' }) },
  ]) {
    const f = frame()
    const nav = open(f)
    const diagram = locate(f, nav, 'aa')
    change(f)
    const next = reconcile(nav, f)
    assert.equal(next.pair, undefined)
    assert.ok(next.notice)
    const table = navigate(next, f, { type: 'table', mode: 'expanded' })
    assert.equal(navigate(table, f, { type: 'compare', pair: nav.pair }), table)
    const back = navigate(diagram, f, { type: 'return' })
    assert.equal(back.mode, undefined)
    assert.equal(back.target, undefined)
    assert.ok(back.notice)
  }
})
