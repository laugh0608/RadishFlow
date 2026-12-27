import type { ComponentView, StreamResult } from './protocol'

export function valueText(value: number | null | undefined, digits = 6) {
  if (value == null || !Number.isFinite(value)) return '—'
  if (value !== 0 && Math.abs(value) < 10 ** -digits) return value.toExponential(3)
  return value.toFixed(digits)
}

export function molarPercent(value?: number) {
  return value == null ? undefined : value * 100
}

export function composition(components: ComponentView[], result?: StreamResult) {
  const fractions = components.map(c => result?.overallMoleFractions[c.id])
  const total = fractions.length && fractions.every(x => x != null)
    ? fractions.reduce((sum, x) => sum + x, 0) : undefined
  return [...fractions, total].map(molarPercent)
}

export function properties(s?: StreamResult) {
  return [s?.temperatureK, s?.pressurePa, s?.totalMolarFlowMolS, s?.overallMolarEnthalpyJPerMol]
}

export const propertiesLabels = ['温度 (K)', '压力 (Pa)', '流量 (mol/s)', '摩尔焓 (J/mol)']
