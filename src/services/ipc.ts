import { invoke } from '@tauri-apps/api/core';

export interface ThemeState {
  current_theme: string;
  // Add other properties that might match the Rust backend later
}

export const ipc = {
  getCurrentTheme: async (): Promise<ThemeState> => {
    return await invoke<ThemeState>('get_current_theme');
  },
  updateTheme: async (theme: string): Promise<void> => {
    return await invoke('update_theme', { theme });
  },
  applyTemplate: async (targetTemplate: string): Promise<void> => {
    return await invoke('apply_template', { targetTemplate });
  },
  rollbackSystem: async (backupId: string): Promise<void> => {
    return await invoke('rollback_system', { backupId });
  }
};
