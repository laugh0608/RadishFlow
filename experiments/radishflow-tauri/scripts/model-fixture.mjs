// Default authoring controls for tests of editing and navigation before
// the model has a confirmed basis or a runnable material path.
export function waitingForModel() {
  return {
    mode: 'paused', runId: null, canPause: false, canResume: false,
    preflight: {
      status: 'missing', components: 'missing', method: 'missing', parameters: 'missing', binding: 'missing',
      issues: [{ category: 'missing', code: 'input', message: '待补全', unitId: null,
        port: null, field: 'basis', componentId: null, streamId: null }],
    },
  }
}
