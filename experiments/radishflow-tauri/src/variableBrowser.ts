import type { Snapshot } from './protocol'
import { diagramObjects, sameObject, type DiagramObject, type ObjectRef } from './diagramObjects.ts'
import { connectionsByStream, feedOutletOwner } from './materialPorts.ts'
import { composition, emptyComposition, emptyOutlet, propertyNames, propertyUnits, propertyKeys } from './streamValues.ts'

export const balanceFields = [
  ['inletEnthalpyFlowW', '入口焓流', 'W'],
  ['outletEnthalpyFlowW', '出口焓流', 'W'],
  ['heatDutyW', '实际热负荷', 'W'],
  ['residualW', '残差', 'W'],
  ['scaledResidual', '归一化残差', '1'],
] as const

export type VariableSource = '规格' | '计划' | '流股结果' | '能量收支'
export type VariableRow = {
  key: string
  object: DiagramObject
  source: VariableSource
  label: string
  unit: string
  value: number | undefined
  note: string
  field: string
}

// Only local navigation keys. Never persist these as project variable references.
// Read the committed graph and the same accepted projection as the cards/table.
export function variableRows(snapshot: Snapshot): VariableRow[] {
  const { graph, result, controls } = snapshot
  if (!graph) return []
  const rows: VariableRow[] = []
  const units = new Map(graph.units.map(unit => [unit.id, unit]))
  const streams = new Map(graph.streams.map(stream => [stream.id, stream]))
  const links = connectionsByStream(graph)
  const readings = new Map(result?.readings.streams.map(row => [row.id, row]))
  const steps = new Map(result?.readings.steps.map(step => [step.unitId, step]))
  const reviews = new Map(controls.basis?.reviews.map(r => [r.unitId, r.streamId]))
  for (const object of diagramObjects(graph)) {
    const { id, attachment } = object
    const unit = object.kind === 'unit' ? units.get(id) : undefined
    const ports = unit?.ports.map(p => [p.name, p.direction, p.streamId])
    function add(source: VariableSource, field: string, label: string, symbol: string,
      value?: number | null, note = '') {
      const reading = source === '流股结果' || source === '能量收支'
      const key = JSON.stringify([object.kind, id, attachment ?? ports, source, field,
        reading ? result?.resultId : null])
      rows.push({ key, object, source, field, label, unit: symbol, value: value ?? undefined,
        note: note || (value != null ? '' : reading ? result ? '未提供' : '暂无当前结果' : '未指定') })
    }

    if (unit) {
      if (unit.kind === 'feed') {
        const port = unit.ports.find(p => p.kind === 'material' && p.direction === 'outlet')
        const outlet = port?.streamId
        const feed = outlet && feedOutletOwner(links.get(outlet) ?? [])?.id === id
          ? streams.get(outlet)?.feed : null
        const state = !outlet ? '未连接' : reviews.get(id) === outlet ? '待复核' : feed ? '' : '待配置'
        add('规格', 'spec-value', '进料温度', 'K', feed?.temperatureK, state)
        add('规格', 'feed-pressure', '进料绝压', 'Pa', feed?.pressurePa, state)
        add('规格', 'feed-flow', '进料总摩尔流量', 'mol/s', feed?.totalMolarFlowMolS, state)
        for (const c of graph.components) {
          const x = feed?.overallMoleFractions[c.id]
          add('规格', 'feed-fraction-' + c.id, '进料组成 · ' + c.name + ' (' + c.id + ')',
            'mol/mol', x, state || (x == null ? '待补全' : ''))
        }
        continue
      }
      const heater = unit.kind === 'heater'
      const flash = unit.kind === 'flash_drum'
      if (heater || flash || unit.kind === 'valve') {
        add('规格', 'equipment-pressure', flash ? '闪蒸绝压' : '出口绝压', 'Pa', unit.outletPressurePa,
          !flash && unit.outletPressurePa == null ? '沿用入口' : '')
        if (heater && unit.heatDutyW != null) add('计划', 'equipment-duty', '热负荷', 'W', unit.heatDutyW)
        else if (heater || flash) add('规格', 'equipment-temperature', flash ? '闪蒸温度' : '出口温度',
          'K', unit.outletTemperatureK, flash && unit.outletPressurePa != null &&
          unit.outletTemperatureK == null ? '绝热' : '')
      }
      const balance = steps.get(id)?.energyBalance
      for (const [field, label, symbol] of balanceFields) {
        add('能量收支', field, label, symbol, balance?.[field])
      }
      continue
    }

    const stream = readings.get(id)
    propertyKeys.forEach((key, i) => {
      add('流股结果', key, propertyNames[i], propertyUnits[i], stream?.[key])
    })
    const fractions = composition(graph.components, stream)
    graph.components.forEach((c, i) => {
      add('流股结果', 'component:' + c.id, '摩尔组成 · ' + c.name + ' (' + c.id + ')',
        'mol%', fractions[i], emptyOutlet(stream) ? emptyComposition : '')
    })
  }
  return rows
}

export function filterVariables(rows: VariableRow[], query: string, selected?: ObjectRef) {
  const terms = query.trim().toLowerCase().split(/\s+/)
  return rows.filter(({ object, source, label, unit, note }) => {
    if (selected && !sameObject(selected, object)) return false
    const fields = [object.id, object.tag, object.name, object.label, object.type, source, label, unit, note]
    const text = fields.join(' ').toLowerCase()
    return terms.every(term => text.includes(term))
  })
}
