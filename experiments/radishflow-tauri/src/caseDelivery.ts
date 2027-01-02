import { nameIssue, openable, reviewedVersionSource } from './caseReview.ts'
import type {
  Action, CaseEntry, CaseVersion, Controls, DeliveryReport, HistoryView, ImportPreview, LibraryView, Snapshot,
} from './protocol.ts'

export function exportVersion(history: HistoryView, snapshotId?: string) {
  return history.versions.find(v => v.snapshotId === (snapshotId ?? history.baseSnapshotId))
}

export function exportIssue(version: CaseVersion) {
  if (version.canExportV1 !== true) return '该版本的进料规格超出交付范围。v1 要求沿用模板的绝压、总摩尔流量和组成。'
}

export function exclusions(entry: CaseEntry, controls: Controls) {
  const omitted: string[] = []
  if (entry.differsFromBase ?? entry.differsFromV0) omitted.push('上次保存与工作基线不同的输入')
  if (controls.dirty) omitted.push('未保存的修改')
  if (controls.pendingDrafts) omitted.push(controls.pendingDrafts + ' 项未应用草稿')
  return omitted
}

export function passes(report: DeliveryReport) {
  return report.compatible === true && !!report.inputs && report.checks.length > 0 &&
    report.checks.every(check => check.status === 'ok' || check.status === 'notice')
}

// Resolve hints only against this local index. The sender's case ID never
// identifies a local record, even if the same string happens to be present.
export function importedCases(library: LibraryView, report: DeliveryReport, plan: ImportPreview) {
  if (!library.loaded || library.active) return
  const local = library.entries.filter(entry => entry.externalOrigin?.fileSha256 === report.fileSha256)
  if (local.length !== plan.existing.length) return
  const names = new Map(plan.existing.map(item => [item.caseId, item.name]))
  if (local.every(entry => names.get(entry.caseId) === entry.name)) return local
}

function only(action: Action, ...keys: string[]) {
  if (!keys.length) return Object.keys(action).length === 1
  return Object.keys(action).length === 2 && 'payload' in action && !!action.payload &&
    Object.keys(action.payload).length === keys.length && keys.every(key => Object.hasOwn(action.payload, key))
}

// The host owns both grants and paths. Restrict the UI to one reviewed operation
// at a time, including while a native picker is in front of the WebView.
export function allowsDelivery(snapshot: Snapshot, action: Action) {
  const { close, controls, graph, library } = snapshot
  const view = library?.delivery
  if (action.command === 'get_snapshot' || action.command === 'resolve_close') return true
  const ready = !!library && !close && controls.phase === 'idle'
  switch (action.command) {
    case 'preview_export': {
      if (!ready || view || !only(action, 'caseId', 'previewId')) return false
      const { active } = library
      if (!graph) return !!reviewedVersionSource(library, action.payload)
      return !!active && !active.authoring && !!library.history && openable(active) &&
        active.caseId === action.payload.caseId && active.previewId === action.payload.previewId
    }
    case 'choose_export': {
      if (!ready || view?.kind !== 'preview' || !only(action, 'exportId', 'snapshotId', 'disclose')) return false
      const { exportId, snapshotId, disclose } = action.payload
      const entry = graph ? library.active : library.entries.find(item => item.caseId === view.caseId)
      return !!entry && !entry.authoring && entry.caseId === view.caseId && openable(entry) &&
        !!exportId && exportId === view.exportId &&
        typeof disclose === 'boolean' && !!snapshotId && exportVersion(view.history, snapshotId)?.canExportV1 === true
    }
    case 'confirm_export':
      return ready && view?.kind === 'destination' && !!view.confirmationId && only(action, 'confirmationId') &&
        view.confirmationId === action.payload.confirmationId && passes(view.report)
    case 'inspect_delivery':
      return ready && !view && !graph && !library.active && only(action)
    case 'inspect_import':
      return ready && !view && !graph && !library.active && library.loaded && only(action)
    case 'prepare_import': {
      if (!ready || graph || view?.kind !== 'inspection' || !view.import || !passes(view.report) ||
        !only(action, 'inspectionId', 'name', 'another')) return false
      const { inspectionId, name, another } = action.payload
      const local = importedCases(library, view.report, view.import)
      return !!local && !!inspectionId && inspectionId === view.import.inspectionId && another === (local.length > 0) &&
        typeof name === 'string' && name === name.trim() && !nameIssue(name, library.entries)
    }
    case 'confirm_import':
      return ready && !graph && !library.active && library.loaded && view?.kind === 'import_confirmation' &&
        passes(view.report) && !!view.confirmationId && only(action, 'confirmationId') &&
        view.confirmationId === action.payload.confirmationId
    case 'dismiss_delivery':
      return ready && !!view && only(action)
    default:
      return !view
  }
}
