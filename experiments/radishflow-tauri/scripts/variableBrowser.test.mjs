import assert from 'node:assert/strict'
import { test } from 'node:test'
import { filterVariables, variableRows } from '../src/variableBrowser.ts'
import { navigate, reconcile } from '../src/streamNavigation.ts'

const port = (direction, streamId) => ({ kind: 'material', direction, name: direction, streamId })

function frame() {
  const feed = { temperatureK: 310, pressurePa: 2e6, totalMolarFlowMolS: 1,
    overallMoleFractions: { a: 0, b: 1 } }
  const graph = { documentId: 'doc', revision: 9, components: [{ id: 'b', name: '乙' }, { id: 'a', name: '甲' }],
    units: [
      { id: 'f', tag: 'same', name: '进料', kind: 'feed', ports: [port('outlet', 'x')] },
      { id: 'h', tag: 'same', name: '换热', kind: 'heater', heatDutyW: 0,
        ports: [port('inlet', 'x'), port('outlet', 'y')] },
    ],
    streams: [{ id: 'x', tag: 'S', name: '入口', feed }, { id: 'y', tag: 'S', name: '出口', feed: null }],
  }
  const result = { resultId: 'r1', readings: {
    streams: ['y', 'x'].map(id => ({ ...structuredClone(feed), id, phases: [{ label: 'overall' }] })),
    steps: [{ unitId: 'h', energyBalance: { heatDutyW: 0, residualW: 1e-10 } }],
  } }
  return { sessionId: 's', viewId: 'v', snapshot: {
    graph, controls: { pendingDrafts: 1 }, result, drafts: [{ unitId: 'h', text: '40 kW' }],
  } }
}

test('inputs, plan, balances and results use applied values and typed object identity, never draft text', () => {
  const f = frame()
  const before = structuredClone(f)
  const rows = variableRows(f.snapshot)
  assert.equal(new Set(rows.map(r => r.key)).size, rows.length)
  assert.deepEqual(filterVariables(rows, 'same 计划 热负荷').map(r => r.value), [0])
  assert.deepEqual(filterVariables(rows, '实际热负荷 W').map(r => r.value), [0])
  assert.equal(filterVariables(rows, '进料组成 甲')[0].value, 0)
  assert.equal(filterVariables(rows, '乙 mol%').length, 2)
  const current = { kind: 'stream', id: 'y' }
  assert.equal(filterVariables(rows, '乙 mol%', current)[0].value, 100)
  assert.equal(filterVariables(rows, '出口绝压')[0].note, '沿用入口')
  assert.deepEqual(f, before)
  assert.deepEqual(variableRows({ graph: null }), [])
})

test('navigation checks view, attachment, field and result, including same-revision withdrawal', () => {
  const f = frame()
  const nav = reconcile(undefined, f)
  const rows = variableRows(f.snapshot)
  const jump = query => ({ type: 'variable', key: filterVariables(rows, query)[0].key, scope: nav.scope })
  const hit = jump('出口 乙 mol%')
  assert.equal(navigate(nav, f, hit).target.column, 'component:b')
  assert.equal(navigate(nav, f, hit).tab, 'composition')
  assert.equal(navigate(nav, f, jump('进料 绝压')).focus.field, 'feed-pressure')
  assert.equal(navigate(nav, f, jump('实际热负荷')).focus.balance, true)
  const changed = { ...f, viewId: 'other' }
  const next = reconcile(nav, changed)
  assert.equal(navigate(next, changed, hit), next)
  f.snapshot.result.resultId = 'r2'
  const current = reconcile(nav, f)
  assert.equal(navigate(current, f, hit), current)
  f.snapshot.result = null
  const waiting = reconcile(current, f)
  assert.equal(navigate(waiting, f, hit), waiting)
  assert.equal(filterVariables(variableRows(f.snapshot), '流股结果').every(r => r.value == null), true)
  f.snapshot.graph.units[0].ports[0].streamId = 'y'
  assert.equal(navigate(waiting, f, jump('进料 绝压')), waiting)
  assert.equal(filterVariables(variableRows(f.snapshot), '进料 绝压')[0].value, undefined)
})

test('missing recipe cells, pending review, absent product and tiny flows retain distinct meanings', () => {
  const { snapshot: s } = frame()
  delete s.graph.streams[0].feed.overallMoleFractions.a
  const lookup = query => filterVariables(variableRows(s), query)[0]
  assert.equal(lookup('进料组成 甲').note, '待补全')
  s.controls.basis = { reviews: [{ unitId: 'f', streamId: 'x' }] }
  assert.equal(lookup('进料温度').note, '待复核')
  const product = s.result.readings.streams[0]
  Object.assign(product, { totalMolarFlowMolS: 0, phases: [] })
  assert.equal(lookup('出口 乙 mol%').value, undefined)
  assert.equal(lookup('出口 乙 mol%').note, '零流量，组成无定义')
  assert.equal(lookup('出口 mol/s').value, 0)
  product.totalMolarFlowMolS = 1e-9
  assert.equal(lookup('出口 乙 mol%').value, 100)
  assert.equal(lookup('出口 mol/s').value, 1e-9)
})
