import { getCurrentWindow } from '@tauri-apps/api/window';

export default function Titlebar() {
  const isTauri = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
  const appWindow = isTauri ? getCurrentWindow() : null;

  return (
    <div
      data-tauri-drag-region
      className="h-10 bg-zinc-950 border-b border-zinc-800 flex items-center justify-between px-4 select-none fixed top-0 left-0 right-0 z-50 text-zinc-400"
    >
      <div className="flex items-center space-x-3 pointer-events-none" data-tauri-drag-region>
        <div className="w-3 h-3 rounded-full bg-violet-500 shadow-[0_0_8px_rgba(139,92,246,0.5)]"></div>
        <span className="text-xs font-semibold tracking-wider text-zinc-300">WinRice Pro</span>
      </div>
      {isTauri && (
        <div className="flex space-x-1">
          <button onClick={() => { if (appWindow) appWindow.minimize().catch(console.error); }} className="w-8 h-8 flex items-center justify-center hover:bg-zinc-800 hover:text-zinc-200 rounded transition-colors" title="Minimize">
            <svg className="w-4 h-4" fill="none" stroke="currentColor" viewBox="0 0 24 24"><path strokeLinecap="round" strokeLinejoin="round" strokeWidth={2} d="M20 12H4" /></svg>
          </button>
          <button onClick={() => { if (appWindow) appWindow.toggleMaximize().catch(console.error); }} className="w-8 h-8 flex items-center justify-center hover:bg-zinc-800 hover:text-zinc-200 rounded transition-colors" title="Maximize">
            <svg className="w-4 h-4" fill="none" stroke="currentColor" viewBox="0 0 24 24"><path strokeLinecap="round" strokeLinejoin="round" strokeWidth={2} d="M4 8h16M4 16h16" /></svg>
          </button>
          <button onClick={() => { if (appWindow) appWindow.close().catch(console.error); }} className="w-8 h-8 flex items-center justify-center hover:bg-red-500 hover:text-white rounded transition-colors" title="Close">
            <svg className="w-4 h-4" fill="none" stroke="currentColor" viewBox="0 0 24 24"><path strokeLinecap="round" strokeLinejoin="round" strokeWidth={2} d="M6 18L18 6M6 6l12 12" /></svg>
          </button>
        </div>
      )}
    </div>
  );
}
