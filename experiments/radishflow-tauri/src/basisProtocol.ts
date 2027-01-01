import type { Action, PackageSummary, Snapshot } from './protocol.ts'
import { connectionsByStream, feedOutletOwner } from './materialPorts.ts'

export type BasisView = {
  schemaVersion: 5 | 6 | 7
  components: { id: string, name: string, streamIds: string[] }[]
  reviews: { unitId: string, streamId: string, reviewId: string | null }[]
  upgradeId: string | null
}

export type BasisAction =
  | { command: 'confirm_feed_review', payload: { reviewId: string } }
  | { command: 'resolve_upgrade', payload: { upgradeId: string, confirm: boolean } }

function exact(obj: object, ...keys: string[]) {
  return !!obj && typeof obj === 'object' && !Array.isArray(obj) &&
    Object.keys(obj).length === keys.length && keys.every(k => Object.hasOwn(obj, k))
}

function text(value: unknown): value is string {
  return typeof value === 'string' && value.trim().length > 0
}

function distinct(ids: string[]) {
  return Array.isArray(ids) && ids.every(text) && new Set(ids).size === ids.length
}

function matches(info: PackageSummary, catalog: Set<string>) {
  return info.packageId === 'synthetic-quaternary-v17' && info.source === 'local-bundled' &&
    text(info.version) && text(info.fingerprint) && info.hasEnthalpy === true &&
    distinct(info.componentIds) && info.componentIds.length === 4 && catalog.size === 4 &&
    info.componentIds.every(id => catalog.has(id))
}

// The manifest describes all available components. The graph can have a
// smaller set, including none, and reports only its own committed feed data.
export function validBasis({ controls: c, graph, library, package: pkg, close }: Snapshot) {
  const basis = c.basis
  if (!library?.active?.authoring) return basis == null
  const { bound, candidate, candidateId } = pkg
  if (!basis) return basis == null && c.canSelectPackage === false &&
    bound == null && candidate == null && candidateId == null
  if (!graph || !exact(basis, 'schemaVersion', 'components', 'reviews', 'upgradeId') ||
      ![5, 6, 7].includes(basis.schemaVersion) || !Array.isArray(basis.reviews) ||
      !Array.isArray(basis.components) || !Array.isArray(graph.components) ||
      !Array.isArray(graph.streams) || typeof c.canSelectPackage !== 'boolean' ||
      (graph.propertyPackageId !== null && graph.propertyPackageId !== 'synthetic-quaternary-v17')) return false
  const current = graph.components.map(row => row?.id)
  if (!distinct(current) || current.length > 4 || (!graph.propertyPackageId && current.length)) return false
  const { components, reviews, upgradeId } = basis
  const offers = new Set(components.map(row => row?.id))
  if (offers.size !== components.length || (!candidate && !bound && offers.size) ||
      (bound !== null && (!bound || !matches(bound, offers) || graph.propertyPackageId !== bound.packageId)) ||
      (candidate !== null ? !candidate || !text(candidateId) || !matches(candidate, offers) : candidateId !== null) ||
      (offers.size && !current.every(id => offers.has(id)))) return false
  const streams = new Map(graph.streams.map(s => [s.id, s]))
  for (const stream of streams.values()) {
    if (!stream.feed) continue
    const z = stream.feed.overallMoleFractions
    if (!z || typeof z !== 'object' || Array.isArray(z) || !Object.keys(z).length ||
        !Object.entries(z).every(([id, value]) => current.includes(id) && Number.isFinite(value))) return false
  }
  for (const row of components) {
    if (!exact(row, 'id', 'name', 'streamIds') || !text(row.name) || !distinct(row.streamIds) ||
        (row.streamIds.length && !current.includes(row.id)) || !row.streamIds.every(id => streams.has(id))) return false
    // Orphan streams aren't Feed projections. Their references still count.
    const used = new Set(row.streamIds)
    for (const s of streams.values()) {
      if (s.feed && used.has(s.id) !== Object.hasOwn(s.feed.overallMoleFractions, row.id)) return false
    }
  }
  const available = !close && c.phase === 'idle' && c.canEdit && !c.pendingDrafts && !c.topology?.preview
  if (c.canSelectPackage && !available) return false
  if (upgradeId !== null && (!text(upgradeId) || candidate || c.canSelectPackage ||
      basis.schemaVersion !== 5 || !graph.propertyPackageId)) return false
  if ((candidate || upgradeId) && (c.historyId || c.saveId || c.layout?.editId ||
      c.layout?.placeId || c.topology?.preview || c.topology?.editId || c.topology?.redoId)) return false
  const owners = connectionsByStream(graph)
  const credentials = new Set([c.saveId, c.historyId, c.topology?.editId, c.topology?.redoId,
    c.layout?.editId, c.layout?.placeId, candidateId, upgradeId])
  const reviewed = new Set<string>()
  for (const row of reviews) {
    if (!exact(row, 'unitId', 'streamId', 'reviewId') || reviewed.has(row.streamId) ||
        !text(row.unitId) || !text(row.streamId) ||
        feedOutletOwner(owners.get(row.streamId) ?? [])?.id !== row.unitId) return false
    reviewed.add(row.streamId)
    if (row.reviewId === null) continue
    const feed = streams.get(row.streamId)?.feed
    if (!text(row.reviewId) || credentials.has(row.reviewId) || !available || !bound ||
        candidate || upgradeId || !feed ||
        !current.every(id => Object.hasOwn(feed.overallMoleFractions, id))) return false
    credentials.add(row.reviewId)
  }
  return true
}

export function basisLocked(snapshot: Snapshot) {
  return !!snapshot.controls.basis && !!(snapshot.package.candidate || snapshot.controls.basis.upgradeId)
}

// No file paths or user-defined package names cross this boundary, including
// when a save-and-close is waiting on explicit v6 consent.
export function allowsBasis(s: Snapshot, action: Action, busy: boolean) {
  const { controls, library, close } = s
  const basis = controls.basis
  if (action.command === 'get_snapshot') return true
  if (action.command === 'resolve_upgrade') {
    return !!basis?.upgradeId && exact(action, 'command', 'payload') &&
      exact(action.payload, 'upgradeId', 'confirm') && action.payload.upgradeId === basis.upgradeId &&
      typeof action.payload.confirm === 'boolean'
  }
  if (basis?.upgradeId) return false
  const ready = !!basis && !busy && !close && controls.phase === 'idle' && controls.canEdit &&
    !controls.pendingDrafts && !controls.topology?.preview
  if (action.command === 'confirm_feed_review') {
    return ready && !!s.package.bound && !s.package.candidate && exact(action, 'command', 'payload') &&
      exact(action.payload, 'reviewId') && text(action.payload.reviewId) &&
      basis.reviews.some(row => row.reviewId === action.payload.reviewId)
  }
  if (!library?.active?.authoring) return true
  const { candidateId } = s.package
  switch (action.command) {
    case 'select_package':
      return ready && controls.canSelectPackage && !candidateId && exact(action, 'command')
    case 'discard_package':
      return !!basis && !close && controls.phase === 'idle' && !!candidateId &&
        exact(action, 'command', 'payload') && exact(action.payload, 'candidateId') &&
        candidateId === action.payload.candidateId
    case 'confirm_components': {
      if (!ready || !controls.canSelectPackage || !candidateId || !exact(action, 'command', 'payload') ||
          !exact(action.payload, 'candidateId', 'componentIds') || candidateId !== action.payload.candidateId) return false
      const ids = action.payload.componentIds
      return distinct(ids) && ids.every(id => basis.components.some(c => c.id === id)) &&
        basis.components.every(c => ids.includes(c.id) || !c.streamIds.length)
    }
    case 'confirm_package':
      return false
    case 'resolve_close':
    case 'close_case':
      return true
    default:
      return !candidateId
  }
}
