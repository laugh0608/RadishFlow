import { test } from 'node:test'
import assert from 'node:assert/strict'
import { reconcile, navigate } from '../src/streamNavigation.ts'
import { composition, properties, valueText } from '../src/streamValues.ts'

function frame() {
  const streams = [{ id: 's-liq', tag: 'S-05' }, { id: 's-vap', tag: 'S-04' }]
  return {
    viewId: '1', sessionId: '2',
    snapshot: {
      graph: { documentId: 'doc', revision: 2, streams,
        units: ['u-valve', 'u-flash', 'u-heater'].map(id => ({ id, ports: [] })) },
      drafts: [{ unitId: 'u-heater', canEdit: true }],
      result: { resultId: '3', readings: { streams: [{ id: 's-vap' }, { id: 's-liq' }] } },
    },
  }
}

const position = { left: 58, top: 45, pageTop: 21 }

function locate(f, mode = 'bottom', id = 's-vap') {
  let nav = reconcile(undefined, f)
  nav = navigate(nav, f, { type: 'table', mode })
  nav = navigate(nav, f, { type: 'tab', tab: 'composition' })
  nav = navigate(nav, f, { type: 'cell', id })
  assert.equal(nav.mode, mode)
  assert.equal(nav.target.id, id)
  assert.equal(nav.target.origin, undefined)
  return navigate(nav, f, { type: 'locate', id, position })
}

test('both products return to their exact table from the diagram or the details card', () => {
  for (const mode of ['bottom', 'expanded']) {
    for (const id of ['s-vap', 's-liq']) {
      for (const details of [false, true]) {
        const f = frame()
        let nav = locate(f, mode, id)
        assert.equal(nav.mode, undefined)
        assert.equal(nav.focus.at, 'diagram')
        if (details) nav = navigate(nav, f, { type: 'details', id })
        assert.equal(nav.target.details, details)
        f.snapshot.controls = { mode: 'paused', pendingDrafts: 1 }
        const back = navigate(nav, f, { type: 'return' })
        assert.equal(back.target.id, id)
        assert.equal(back.mode, mode)
        assert.equal(back.tab, 'composition')
        assert.deepEqual(back.focus.restore, { ...position, mode, tab: 'composition' })
        assert.equal(back.target.origin, undefined)
      }
    }
  }
})

test('changing the selected object abandons the old return while a diagram pick selects a table row', () => {
  const f = frame()
  for (const action of [{ type: 'device', device: 'u-flash' }, { type: 'device', device: 'u-valve' },
    { type: 'diagram', id: 's-liq' },
    { type: 'details', id: 's-liq' }, { type: 'device', device: 'u-heater' }]) {
    const changed = navigate(locate(f), f, action)
    assert.equal(changed.target.origin, undefined)
    if (action.device) {
      assert.equal(changed.focus.at, action.device === 'u-heater' ? 'editor' : 'unit')
      assert.equal(changed.target.device, action.device)
    }
    assert.equal(navigate(changed, f, { type: 'return' }), changed)
  }
  const opened = navigate(locate(f), f, { type: 'table', mode: 'bottom' })
  const switched = navigate(opened, f, { type: 'diagram', id: 's-liq' })
  assert.equal(switched.mode, 'bottom')
  assert.equal(switched.target.id, 's-liq')
})

test('the same revision or tag cannot reinstate an obsolete selection or a detached return', () => {
  for (const change of [
    f => { f.viewId = 'other' }, f => { f.sessionId = 'other' },
    f => { f.snapshot.graph.documentId = 'other' }, f => { f.snapshot.result.resultId = '4' },
    f => { f.snapshot.graph.streams[1].id = 'same-tag' },
    f => { f.snapshot.result.readings.streams.shift() }, f => { f.snapshot.result = null },
  ]) {
    const f = frame()
    const nav = locate(f)
    change(f)
    const next = navigate(nav, f, { type: 'return' })
    assert.equal(next.target, undefined)
    assert.ok(next.notice)
    assert.equal(reconcile(next, frame()).target, undefined)
  }
})

test('withdrawn results keep the open table but cannot navigate to an existing object', () => {
  const f = frame()
  const open = navigate(locate(f), f, { type: 'return' })
  f.snapshot.result = null
  const empty = reconcile(open, f)
  assert.equal(empty.mode, 'bottom')
  assert.equal(empty.tab, 'composition')
  assert.equal(empty.target, undefined)
  for (const type of ['cell', 'details', 'diagram', 'locate']) {
    assert.equal(navigate(empty, f, { type, id: 's-vap', position }), empty)
  }
})

test('mol% is keyed by component, summed before formatting and never fills missing data with zero', () => {
  const ids = ['b', 'a', 'c'].map(id => ({ id }))
  const stream = { overallMoleFractions: { a: 0, b: 0.333333333, c: 0.666666667 } }
  assert.deepEqual(composition(ids, stream), [0.333333333 * 100, 0, 0.666666667 * 100, 100])
  delete stream.overallMoleFractions.c
  assert.deepEqual(composition(ids, stream).map(x => valueText(x)), ['33.333333', '0.000000', '—', '—'])
  assert.equal(composition([], stream).at(-1), undefined)
  const thirds = { overallMoleFractions: { a: 1 / 3, b: 1 / 3, c: 1 / 3 } }
  assert.deepEqual(composition(ids, thirds).map(x => valueText(x)),
    ['33.333333', '33.333333', '33.333333', '100.000000'])
  assert.deepEqual(properties().map(x => valueText(x)), ['—', '—', '—', '—'])
  assert.equal(valueText(-7.4e-10), '-7.400e-10')
})
