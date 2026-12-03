import React, { createContext, useContext, useState, useEffect, ReactNode } from 'react';
import { ipc, ThemeState } from '../services/ipc';

interface ThemeContextProps {
  themeState: ThemeState | null;
  setTheme: (themeId: string) => Promise<void>;
  applyTemplate: (templateId: string) => Promise<void>;
  rollback: (backupId: string) => Promise<void>;
  loading: boolean;
  error: string | null;
}

const ThemeContext = createContext<ThemeContextProps | undefined>(undefined);

export const ThemeProvider: React.FC<{ children: ReactNode }> = ({ children }) => {
  const [themeState, setThemeState] = useState<ThemeState | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    const fetchInitialTheme = async () => {
      try {
        setLoading(true);
        const state = await ipc.getCurrentTheme();
        setThemeState(state);
      } catch (err: any) {
        setError(err.toString());
      } finally {
        setLoading(false);
      }
    };
    
    fetchInitialTheme();
  }, []);

  const setTheme = async (themeId: string) => {
    try {
      setLoading(true);
      await ipc.updateTheme(themeId);
      const newState = await ipc.getCurrentTheme();
      setThemeState(newState);
      setError(null);
    } catch (err: any) {
      setError(err.toString());
    } finally {
      setLoading(false);
    }
  };

  const applyTemplate = async (templateId: string) => {
    try {
      setLoading(true);
      await ipc.applyTemplate(templateId);
      const newState = await ipc.getCurrentTheme();
      setThemeState(newState);
      setError(null);
    } catch (err: any) {
      setError(err.toString());
    } finally {
      setLoading(false);
    }
  };

  const rollback = async (backupId: string) => {
    try {
      setLoading(true);
      await ipc.rollbackSystem(backupId);
      const newState = await ipc.getCurrentTheme();
      setThemeState(newState);
      setError(null);
    } catch (err: any) {
      setError(err.toString());
    } finally {
      setLoading(false);
    }
  };

  return (
    <ThemeContext.Provider value={{ themeState, setTheme, applyTemplate, rollback, loading, error }}>
      {children}
    </ThemeContext.Provider>
  );
};

export const useTheme = () => {
  const context = useContext(ThemeContext);
  if (context === undefined) {
    throw new Error('useTheme must be used within a ThemeProvider');
  }
  return context;
};
