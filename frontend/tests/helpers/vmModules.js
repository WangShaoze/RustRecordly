import vm from 'node:vm'

export function createLocalStorage() {
  const values = new Map()
  return {
    getItem(key) {
      return values.has(key) ? values.get(key) : null
    },
    setItem(key, value) {
      values.set(key, String(value))
    },
    removeItem(key) {
      values.delete(key)
    },
  }
}

export function stripSetupImports(script) {
  return script.replace(
    /^[ \t]*import\s+(?:[\s\S]*?\s+from\s+)?['"][^'"]+['"];?[ \t]*(?:\r?\n|$)/gm,
    '',
  )
}

export function exportToExpression(script) {
  return script.replace(/export\s+(?=async\s+function|function|const|let)/g, '')
}

export function executeInContext(code, globals) {
  const context = vm.createContext(globals)
  new vm.Script(code).runInContext(context)
  return context.exports
}
