// Canonical inputs for protocol/connection fixtures. Values never come from the UI.
export const inputs = {
  heaterDutyW: 40000, feedTemperatureK: 330, temperatureSpecified: false, propertyPackageId: null,
  feedPressurePa: 5000000, pressureSpecified: false, totalMolarFlowMolS: 10,
  overallMoleFractions: { 'comp-a': 0.22, 'comp-b': 0.18, 'comp-c': 0.25, 'comp-d': 0.35 },
}

export function history(base, ids) {
  return {
    baseSnapshotId: base, saved: inputs, current: inputs,
    versions: ids.map((snapshotId, number) => ({ snapshotId, number, canExportV1: true, inputs })),
  }
}
