// Bridge to the Rust core: every call is api(method, args) → JSON.
const T = window.__TAURI__;

export const inTauri = !!T;

export async function call(method, args = {}) {
  if (!T) throw new Error('Clinical Hours Tracker has to run inside the app window.');
  return T.core.invoke('api', { method, args });
}

export function invoke(cmd, args = {}) { return T ? T.core.invoke(cmd, args) : Promise.resolve(); }

export function on(event, fn) {
  if (!T) return () => {};
  let un = null;
  T.event.listen(event, e => fn(e.payload)).then(u => { un = u; });
  return () => un && un();
}

/** Messages from the core are plain strings; anything else becomes one. */
export function errText(e) { return typeof e === 'string' ? e : (e && e.message) || String(e); }
