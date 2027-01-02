import { readFileSync } from 'node:fs'

const file = new URL('../../../examples/automation/pr76-v17-synthetic/acyclic.rfproj.json', import.meta.url)
export const tags = {
  'u-feed': 'F-101', 'u-heater': 'E-101', 'u-valve': 'VLV-101', 'u-flash': 'V-101',
  's-feed': 'S-01', 's-heated': 'S-02', 's-throttled': 'S-03', 's-vap': 'S-04', 's-liq': 'S-05',
}

export function sample() {
  const { document } = JSON.parse(readFileSync(file, 'utf8'))
  const { units, streams } = document.flowsheet
  const graph = {
    documentId: document.metadata.documentId, revision: document.revision,
    units: Object.values(units).reverse().map(u => ({
      ...u, tag: tags[u.id], ports: u.ports.reverse().map(p => ({ ...p, streamId: p.stream_id })),
    })),
    streams: Object.values(streams).reverse().map(s => ({ ...s, tag: tags[s.id] })),
  }
  return { viewId: '1', sessionId: '2', snapshot: { graph, result: null, drafts: [
    { unitId: 'u-heater', canEdit: true }, { unitId: 'u-feed', canEdit: true },
  ] } }
}
